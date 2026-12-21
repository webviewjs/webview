use std::{
  cell::{Cell, Ref, RefCell},
  collections::HashMap,
  rc::Rc,
};
// wry::WebView is not Send, so Rc (not Arc) is correct here — everything
// runs on the main thread.

use napi::{
  bindgen_prelude::FunctionRef,
  threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode},
  Env, Result,
};
use napi_derive::*;
use std::sync::Arc;
use tao::window::Window;
use wry::{
  http::Request, DragDropEvent, NewWindowFeatures, NewWindowResponse, PageLoadEvent, Rect,
  WebViewBuilder,
};

use crate::browser_window::next_protocol_id;
use crate::deferred_release::defer_release;
use crate::node_event_loop::note_js_dispatch;
use crate::thread_bound::ThreadBound;
use crate::types::*;
use crate::web_context::JsWebContext;

#[cfg(gtk_unix)]
use tao::platform::unix::WindowExtUnix;

#[cfg(gtk_unix)]
use wry::WebViewBuilderExtUnix;

/// Shared reference to the webview event dispatch callback.
/// The `Arc<WebviewEventThreadsafeFunction>` wrapper lets us cheaply clone the pointer into
/// `Send + Sync` closures (e.g. `with_new_window_req_handler`).
pub(crate) type WebviewEventHandlerRef = Rc<RefCell<Option<Arc<WebviewEventThreadsafeFunction>>>>;
pub(crate) type WebviewResource = Rc<RefCell<Option<Rc<wry::WebView>>>>;

/// `with_navigation_handler` doesn't require `Send`, so `FunctionRef` is fine.
pub(crate) type WebviewBoolHandlerRef = Rc<RefCell<Option<FunctionRef<String, bool>>>>;
pub(crate) type WebviewNewWindowHandlerRef =
  Rc<RefCell<Option<FunctionRef<WebviewEventPayload, bool>>>>;
/// JS `onIpcMessage` handler. The IPC callback clones it out before calling, so user code
/// may replace or dispose it while it runs.
type IpcHandlerRef = Rc<FunctionRef<IpcMessage, ()>>;

/// Fire a `WebviewEventPayload` via the TSF event dispatch.  Non-blocking: the
/// call is queued to libuv and executed on the JS thread.
fn dispatch_event(handler: &WebviewEventHandlerRef, payload: WebviewEventPayload) {
  let borrowed = handler.borrow();
  if let Some(tsf) = borrowed.as_ref() {
    let _ = tsf.call(Ok(payload), ThreadsafeFunctionCallMode::NonBlocking);
  }
}

/// Call a sync bool JS handler; returns `true` (allow) on missing handler or error.
fn call_bool_handler(handler: &WebviewBoolHandlerRef, env: Env, url: String) -> bool {
  let borrowed = handler.borrow();
  borrowed
    .as_ref()
    .and_then(|func_ref| func_ref.borrow_back(&env).ok())
    .and_then(|func| {
      note_js_dispatch();
      func.call(url).ok()
    })
    .unwrap_or(true)
}

/// Call a sync new-window guard; returns `true` (allow) on missing handler or error.
fn call_new_window_handler(
  handler: &WebviewNewWindowHandlerRef,
  env: Env,
  event: WebviewEventPayload,
) -> bool {
  let borrowed = handler.borrow();
  borrowed
    .as_ref()
    .and_then(|func_ref| func_ref.borrow_back(&env).ok())
    .and_then(|func| {
      note_js_dispatch();
      func.call(event).ok()
    })
    .unwrap_or(true)
}

fn new_window_response(navigation_allowed: bool, request_allowed: bool) -> NewWindowResponse {
  if navigation_allowed && request_allowed {
    NewWindowResponse::Allow
  } else {
    NewWindowResponse::Deny
  }
}

/// Fixed IPC body sent by the drag-region helper. It carries no arguments, so
/// page content can only ask its own window to start a native drag.
const DRAG_REGION_MESSAGE: &str = "__webviewjs_start_dragging__";
const TOGGLE_MAXIMIZE_MESSAGE: &str = "__webviewjs_toggle_maximize__";
const DRAG_REGION_MESSAGE_PLACEHOLDER: &str = "__WEBVIEWJS_DRAG_REGION_MESSAGE__";
const TOGGLE_MAXIMIZE_MESSAGE_PLACEHOLDER: &str = "__WEBVIEWJS_TOGGLE_MAXIMIZE_MESSAGE__";
const DRAG_REGION_OS_NAME_PLACEHOLDER: &str = "__WEBVIEWJS_OS_NAME__";
const IPC_ALIAS_NAME_PLACEHOLDER: &str = "__WEBVIEWJS_IPC_ALIAS_NAME__";
const EXPOSE_CONFIG_PLACEHOLDER: &str = "__WEBVIEWJS_EXPOSE_CONFIG__";

fn toggle_maximize_state(
  resizable: bool,
  is_maximized: impl FnOnce() -> bool,
  is_maximizable: impl FnOnce() -> bool,
) -> Option<bool> {
  if !resizable {
    return None;
  }
  if is_maximized() {
    return Some(false);
  }
  if is_maximizable() {
    return Some(true);
  }
  None
}

fn drag_region_script() -> String {
  let os_name = serde_json::to_string(std::env::consts::OS).expect("OS name is serializable");
  include_str!("scripts/drag_region_script.js")
    .replace(DRAG_REGION_MESSAGE_PLACEHOLDER, DRAG_REGION_MESSAGE)
    .replace(TOGGLE_MAXIMIZE_MESSAGE_PLACEHOLDER, TOGGLE_MAXIMIZE_MESSAGE)
    .replace(DRAG_REGION_OS_NAME_PLACEHOLDER, &os_name)
}

fn ipc_alias_script(ipc_name: &str) -> String {
  let name_json = serde_json::to_string(ipc_name).unwrap_or_else(|_| format!("\"{}\"", ipc_name));
  include_str!("scripts/ipc_alias_script.js").replace(IPC_ALIAS_NAME_PLACEHOLDER, &name_json)
}

pub(crate) fn protocol_error_response(
  message: &str,
) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
  wry::http::Response::builder()
    .status(500)
    .header("Content-Type", "text/plain")
    .body(std::borrow::Cow::Owned(message.as_bytes().to_vec()))
    .expect("static protocol fallback response is valid")
}

pub(crate) fn respond_protocol_error(responders: &ProtocolPendingMap, id: u32, message: &str) {
  if let Some(responder) = responders.borrow_mut().remove(&id) {
    responder.respond(protocol_error_response(message));
  }
}

/// Internal type alias for async protocol pending-responder maps.
pub(crate) type ProtocolPendingMap = Rc<RefCell<HashMap<u32, wry::RequestAsyncResponder>>>;
/// Internal type alias for async protocol JS handler.
pub(crate) type ProtocolHandlerRef = Rc<RefCell<Option<FunctionRef<ProtocolRequest, ()>>>>;
/// Internal type alias for async protocol ID counter.
pub(crate) type ProtocolCounterRef = Rc<Cell<u32>>;

struct ProtocolHandlerState {
  handler: ProtocolHandlerRef,
  responders: ProtocolPendingMap,
  next_id: ProtocolCounterRef,
  env: Env,
}

fn handle_protocol_request(
  state: &ProtocolHandlerState,
  req: Request<Vec<u8>>,
  responder: wry::RequestAsyncResponder,
) {
  let id = next_protocol_id(&state.next_id);
  state.responders.borrow_mut().insert(id, responder);

  let headers = req
    .headers()
    .iter()
    .map(|(key, value)| HeaderData {
      key: key.as_str().to_owned(),
      value: value.to_str().ok().map(str::to_owned),
    })
    .collect();
  let request = ProtocolRequest {
    id,
    url: req.uri().to_string(),
    method: req.method().to_string(),
    headers,
    body: req.body().to_vec().into(),
  };

  let borrowed = state.handler.borrow();
  let callback_result = borrowed
    .as_ref()
    .ok_or("Protocol handler is not registered")
    .and_then(|func_ref| {
      func_ref
        .borrow_back(&state.env)
        .map_err(|_| "Protocol handler is unavailable")
    })
    .and_then(|func| {
      note_js_dispatch();
      func
        .call(request)
        .map_err(|_| "Protocol handler invocation failed")
    });

  if let Err(message) = callback_result {
    respond_protocol_error(&state.responders, id, message);
  }
}

/// JS callback that answers a page's permission request.
pub(crate) type PermissionHandlerRef =
  FunctionRef<WebviewPermissionKind, WebviewPermissionResponse>;

fn call_permission_handler(
  handler: &PermissionHandlerRef,
  env: Env,
  kind: wry::PermissionKind,
) -> wry::PermissionResponse {
  let response = handler.borrow_back(&env).ok().and_then(|func| {
    note_js_dispatch();
    func.call(permission_kind_to_js(kind)).ok()
  });

  // A handler that throws or returns an unknown value leaves the decision to the platform.
  response
    .map(permission_response_to_wry)
    .unwrap_or(wry::PermissionResponse::Default)
}

fn permission_kind_to_js(kind: wry::PermissionKind) -> WebviewPermissionKind {
  use wry::PermissionKind;

  match kind {
    PermissionKind::Microphone => WebviewPermissionKind::Microphone,
    PermissionKind::Camera => WebviewPermissionKind::Camera,
    PermissionKind::Geolocation => WebviewPermissionKind::Geolocation,
    PermissionKind::Notifications => WebviewPermissionKind::Notifications,
    PermissionKind::ClipboardRead => WebviewPermissionKind::ClipboardRead,
    PermissionKind::DisplayCapture => WebviewPermissionKind::DisplayCapture,
    PermissionKind::Midi => WebviewPermissionKind::Midi,
    PermissionKind::Sensors => WebviewPermissionKind::Sensors,
    PermissionKind::MediaKeySystemAccess => WebviewPermissionKind::MediaKeySystemAccess,
    PermissionKind::LocalFonts => WebviewPermissionKind::LocalFonts,
    PermissionKind::WindowManagement => WebviewPermissionKind::WindowManagement,
    PermissionKind::PointerLock => WebviewPermissionKind::PointerLock,
    PermissionKind::AutomaticDownloads => WebviewPermissionKind::AutomaticDownloads,
    PermissionKind::FileSystemAccess => WebviewPermissionKind::FileSystemAccess,
    PermissionKind::Autoplay => WebviewPermissionKind::Autoplay,
    _ => WebviewPermissionKind::Other,
  }
}

fn permission_response_to_wry(response: WebviewPermissionResponse) -> wry::PermissionResponse {
  match response {
    WebviewPermissionResponse::Allow => wry::PermissionResponse::Allow,
    WebviewPermissionResponse::Deny => wry::PermissionResponse::Deny,
    WebviewPermissionResponse::Default => wry::PermissionResponse::Default,
  }
}

pub(crate) struct ProtocolRegistration {
  pub(crate) name: String,
  pub(crate) handler: ProtocolHandlerRef,
}

#[napi]
pub type WebviewEventThreadsafeFunction = ThreadsafeFunction<
  WebviewEventPayload,
  (),
  WebviewEventPayload,
  napi::Status,
  true, // CalleeHandled
  true, // Weak
>;
#[napi]
pub type WebviewScriptThreadsafeFunction = ThreadsafeFunction<
  String,
  (),
  String,
  napi::Status,
  true, // CalleeHandled
  true, // Weak
>;

pub(crate) struct WebviewCreateContext<'a> {
  pub(crate) protocols: &'a [ProtocolRegistration],
  pub(crate) protocol_responders: ProtocolPendingMap,
  pub(crate) protocol_next_id: ProtocolCounterRef,
  pub(crate) event_handler: Option<WebviewEventThreadsafeFunction>,
  pub(crate) navigation_handler: Option<FunctionRef<String, bool>>,
  pub(crate) new_window_handler: Option<FunctionRef<WebviewEventPayload, bool>>,
  pub(crate) permission_handler: Option<PermissionHandlerRef>,
}

impl Default for WebviewOptions {
  fn default() -> Self {
    Self {
      url: None,
      html: None,
      width: None,
      height: None,
      x: None,
      y: None,
      enable_devtools: Some(true),
      incognito: Some(false),
      user_agent: Some("WebviewJS".to_owned()),
      child: Some(false),
      preload: None,
      transparent: Some(false),
      theme: None,
      hotkeys_zoom: Some(true),
      clipboard: Some(true),
      autoplay: Some(true),
      back_forward_navigation_gestures: Some(true),
      ipc_name: None,
      auto_normalize_load_url: Some(true),
      use_https_scheme: Some(false),
      enable_drag_region_helpers: Some(true),
      native_file_drop: Some(false),
      accept_first_mouse: None,
      focused: None,
      profile_name: None,
    }
  }
}

fn should_register_native_file_drop(native_file_drop: Option<bool>) -> bool {
  native_file_drop == Some(true)
}

fn drag_drop_event_payload(event: DragDropEvent) -> Option<WebviewEventPayload> {
  let (event_type, paths, position) = match event {
    DragDropEvent::Enter { paths, position } => (
      WebviewEventType::DragEnter,
      Some(
        paths
          .into_iter()
          .map(|path| path.to_string_lossy().into_owned())
          .collect(),
      ),
      Some(position),
    ),
    DragDropEvent::Over { position } => (WebviewEventType::DragOver, None, Some(position)),
    DragDropEvent::Drop { paths, position } => (
      WebviewEventType::DragDrop,
      Some(
        paths
          .into_iter()
          .map(|path| path.to_string_lossy().into_owned())
          .collect(),
      ),
      Some(position),
    ),
    DragDropEvent::Leave => (WebviewEventType::DragLeave, None, None),
    _ => return None,
  };

  Some(WebviewEventPayload {
    event: event_type.name().to_owned(),
    paths,
    position: position.map(|(x, y)| WebviewWindowPosition {
      x: f64::from(x),
      y: f64::from(y),
    }),
    ..Default::default()
  })
}

#[napi(js_name = "Webview")]
pub struct JsWebview {
  // Rc is shared with the owning BrowserWindow so the WebView stays alive
  // even if JS garbage-collects this handle.
  pub(crate) webview_inner: WebviewResource,
  ipc_state: Rc<RefCell<Option<IpcHandlerRef>>>,
  disposed: Rc<Cell<bool>>,
  #[cfg(target_os = "windows")]
  auto_normalize_load_url: bool,
  #[cfg(target_os = "windows")]
  protocols: Vec<String>,
  #[cfg(target_os = "windows")]
  https_scheme_enabled: bool,
}

#[napi]
impl JsWebview {
  pub(crate) fn create(
    env: &Env,
    window: &Arc<Window>,
    options: WebviewOptions,
    web_context: Option<&mut crate::web_context::JsWebContext>,
    create_context: WebviewCreateContext<'_>,
  ) -> Result<Self> {
    let WebviewCreateContext {
      protocols,
      protocol_responders,
      protocol_next_id,
      event_handler,
      navigation_handler,
      new_window_handler,
      permission_handler,
    } = create_context;
    let event_handler = Rc::new(RefCell::new(event_handler.map(Arc::new)));
    let nav_handler = Rc::new(RefCell::new(navigation_handler));
    let new_window_handler = Rc::new(RefCell::new(new_window_handler));
    let mut context = web_context.map(JsWebContext::inner).transpose()?;
    let mut webview = if let Some(ctx) = context.as_mut() {
      WebViewBuilder::new_with_web_context(&mut *ctx)
    } else {
      WebViewBuilder::new()
    };

    if let Some(devtools) = options.enable_devtools {
      webview = webview.with_devtools(devtools);
    }

    #[cfg(target_os = "windows")]
    if let Some(https_enabled) = options.use_https_scheme {
      use wry::WebViewBuilderExtWindows;
      webview = webview.with_https_scheme(https_enabled);
    }

    #[cfg(target_os = "windows")]
    if let Some(profile_name) = options.profile_name.as_deref() {
      use wry::WebViewBuilderExtWindows;
      webview = webview.with_profile_name(profile_name);
    }

    // Only pin the webview to explicit bounds when the caller asked for it.
    // Leaving bounds unset lets wry fill the parent window and automatically
    // resize via its WM_SIZE subclass — this prevents the black-border artifact
    // when the window is maximised or resized.
    // Child webviews always need explicit bounds to position correctly inside
    // their parent.
    //
    // On macOS we always use build_as_child (adding as an NSView subview instead
    // of replacing the NSWindow's contentView).  wry's non-child path calls
    // setContentView which breaks Tao's invariant that the content view remains
    // its own native view subclass, crashing on window focus change.
    // So on macOS a full-window webview also needs explicit bounds.
    let is_child = options.child.unwrap_or(false);
    let _ = is_child; // used on non-macOS paths below
    #[cfg(target_os = "macos")]
    let needs_bounds = true; // always set bounds on macOS (child path requires it)
    #[cfg(not(target_os = "macos"))]
    let needs_bounds = is_child
      || options.x.is_some()
      || options.y.is_some()
      || options.width.is_some()
      || options.height.is_some();

    if needs_bounds {
      // For full-window webviews on macOS derive the initial size from the window.
      #[cfg(target_os = "macos")]
      let (default_w, default_h) = {
        let s = window.inner_size();
        (s.width as f64, s.height as f64)
      };
      #[cfg(not(target_os = "macos"))]
      let (default_w, default_h) = (800.0_f64, 600.0_f64);

      webview = webview.with_bounds(Rect {
        position: dpi::LogicalPosition::new(options.x.unwrap_or(0.0), options.y.unwrap_or(0.0))
          .into(),
        size: dpi::PhysicalSize::new(
          options.width.map(|w| w as u32).unwrap_or(default_w as u32),
          options.height.map(|h| h as u32).unwrap_or(default_h as u32),
        )
        .into(),
      });
    }

    if let Some(incognito) = options.incognito {
      webview = webview.with_incognito(incognito);
    }

    if let Some(preload) = options.preload {
      webview = webview.with_initialization_script(&preload);
    }

    if let Some(transparent) = options.transparent {
      webview = webview.with_transparent(transparent);
    }

    if let Some(accept) = options.accept_first_mouse {
      webview = webview.with_accept_first_mouse(accept);
    }

    if let Some(focused) = options.focused {
      webview = webview.with_focused(focused);
    }

    if let Some(autoplay) = options.autoplay {
      webview = webview.with_autoplay(autoplay);
    }

    if let Some(clipboard) = options.clipboard {
      webview = webview.with_clipboard(clipboard);
    }

    if let Some(gestures) = options.back_forward_navigation_gestures {
      webview = webview.with_back_forward_navigation_gestures(gestures);
    }

    if let Some(zoom) = options.hotkeys_zoom {
      webview = webview.with_hotkeys_zoom(zoom);
    }

    #[cfg(target_os = "windows")]
    if let Some(theme) = options.theme {
      use wry::WebViewBuilderExtWindows;
      let t = match theme {
        Theme::Light => wry::Theme::Light,
        Theme::Dark => wry::Theme::Dark,
        _ => wry::Theme::Auto,
      };
      webview = webview.with_theme(t);
    }

    if let Some(user_agent) = options.user_agent {
      webview = webview.with_user_agent(&user_agent);
    }

    if let Some(html) = options.html {
      webview = webview.with_html(&html);
    }

    if let Some(url) = options.url {
      webview = webview.with_url(&url);
    }

    // ── IPC name alias ────────────────────────────────────────────────────────
    // wry always exposes `window.ipc`; create an alias under a custom name.
    if let Some(ref ipc_name) = options.ipc_name {
      if ipc_name != "ipc" {
        let alias = ipc_alias_script(ipc_name);
        webview = webview.with_initialization_script(&alias);
      }
    }

    // ── Drag-region helper ────────────────────────────────────────────────────
    // The IPC handler below consumes the helper's message, so it is gated on the same flag.
    let drag_region_helpers = options.enable_drag_region_helpers.unwrap_or(true);
    if drag_region_helpers {
      webview = webview.with_initialization_script(drag_region_script());
    }

    if should_register_native_file_drop(options.native_file_drop) {
      let ev_rc = Rc::clone(&event_handler);
      webview = webview.with_drag_drop_handler(move |event| {
        if let Some(payload) = drag_drop_event_payload(event) {
          dispatch_event(&ev_rc, payload);
        }
        true
      });
    }

    // ── Navigation handler ────────────────────────────────────────────────────
    {
      let nav_rc = Rc::clone(&nav_handler);
      let ev_rc = Rc::clone(&event_handler);
      let env_c = *env;
      webview = webview.with_navigation_handler(move |url: String| -> bool {
        let details = WebviewEventPayload {
          event: WebviewEventType::NavigationStarted.name().to_owned(),
          url: Some(url.clone()),
          target: Some("current".to_owned()),
          ..Default::default()
        };
        dispatch_event(&ev_rc, details);
        call_bool_handler(&nav_rc, env_c, url)
      });
    }

    // ── Permission handler ────────────────────────────────────────────────────
    // Like custom protocols, wry requires Send + Sync here, but the desktop
    // backends ask for permissions on the main thread.
    if let Some(handler) = permission_handler {
      let state = ThreadBound::new((handler, *env));
      webview = webview.with_permission_handler(move |kind| match state.get() {
        Some((handler, env)) => call_permission_handler(handler, *env, kind),
        None => wry::PermissionResponse::Default,
      });
    }

    // ── Page-load handler ─────────────────────────────────────────────────────
    {
      let ev_rc = Rc::clone(&event_handler);
      webview = webview.with_on_page_load_handler(move |event: PageLoadEvent, url: String| {
        let ev_type = match event {
          PageLoadEvent::Started => WebviewEventType::PageLoadStarted,
          PageLoadEvent::Finished => WebviewEventType::PageLoadFinished,
        };
        dispatch_event(
          &ev_rc,
          WebviewEventPayload {
            event: ev_type.name().to_owned(),
            url: Some(url),
            ..Default::default()
          },
        );
      });
    }

    // ── Document title changed handler ────────────────────────────────────────
    {
      let ev_rc = Rc::clone(&event_handler);
      webview = webview.with_document_title_changed_handler(move |title: String| {
        dispatch_event(
          &ev_rc,
          WebviewEventPayload {
            event: WebviewEventType::TitleChanged.name().to_owned(),
            title: Some(title),
            ..Default::default()
          },
        );
      });
    }

    // ── Download started handler ──────────────────────────────────────────────
    {
      let ev_rc = Rc::clone(&event_handler);
      webview = webview.with_download_started_handler(
        move |url: String, _dest: &mut std::path::PathBuf| -> bool {
          dispatch_event(
            &ev_rc,
            WebviewEventPayload {
              event: WebviewEventType::DownloadStarted.name().to_owned(),
              url: Some(url),
              ..Default::default()
            },
          );
          true // always allow; users control via event listener
        },
      );
    }

    // ── Download completed handler ────────────────────────────────────────────
    {
      let ev_rc = Rc::clone(&event_handler);
      webview = webview.with_download_completed_handler(
        move |url: String, _path: Option<std::path::PathBuf>, success: bool| {
          dispatch_event(
            &ev_rc,
            WebviewEventPayload {
              event: WebviewEventType::DownloadCompleted.name().to_owned(),
              url: Some(url),
              success: Some(success),
              ..Default::default()
            },
          );
        },
      );
    }

    // ── New window request handler ────────────────────────────────────────────
    // Wry requires this callback for `window.open` / `target="_blank"` requests.
    // On Windows Wry executes the callback through its message-loop dispatcher
    // after the WebView2 COM event returns, so the synchronous navigation guard
    // can be called here without crossing the COM callback directly into JS.
    // The ThreadsafeFunction remains necessary for the observational event.
    {
      let tsf_clone = event_handler.borrow().as_ref().map(Arc::clone);
      let nav_rc = Rc::clone(&nav_handler);
      let new_window_rc = Rc::clone(&new_window_handler);
      let env_c = *env;
      if tsf_clone.is_some()
        || nav_handler.borrow().is_some()
        || new_window_handler.borrow().is_some()
      {
        webview = webview.with_new_window_req_handler(
          move |url: String, features: NewWindowFeatures| -> NewWindowResponse {
            let window_features = WebviewNewWindowFeatures {
              size: features.size.map(|size| WebviewWindowSize {
                width: size.width,
                height: size.height,
              }),
              position: features.position.map(|position| WebviewWindowPosition {
                x: position.x,
                y: position.y,
              }),
            };
            let event = WebviewEventPayload {
              event: WebviewEventType::NewWindowRequested.name().to_owned(),
              url: Some(url.clone()),
              target: Some("new-window".to_owned()),
              window_features: if window_features.size.is_some()
                || window_features.position.is_some()
              {
                Some(window_features)
              } else {
                None
              },
              ..Default::default()
            };
            if let Some(tsf) = &tsf_clone {
              let _ = tsf.call(Ok(event.clone()), ThreadsafeFunctionCallMode::NonBlocking);
            }

            let navigation_allowed = call_bool_handler(&nav_rc, env_c, url);
            let new_window_allowed = call_new_window_handler(&new_window_rc, env_c, event);
            new_window_response(navigation_allowed, new_window_allowed)
          },
        );
      }
    }

    // ── Custom protocols (async) ──────────────────────────────────────────────
    // wry requires a Send + Sync handler, but the desktop backends call it on
    // the main thread, so the JS state is bound to that thread.
    for protocol in protocols {
      let state = ThreadBound::new(ProtocolHandlerState {
        handler: Rc::clone(&protocol.handler),
        responders: Rc::clone(&protocol_responders),
        next_id: Rc::clone(&protocol_next_id),
        env: *env,
      });

      webview = webview.with_asynchronous_custom_protocol(
        protocol.name.clone(),
        move |_id, req, responder| match state.get() {
          Some(state) => handle_protocol_request(state, req, responder),
          None => responder.respond(protocol_error_response(
            "Protocol handler was called off the main thread",
          )),
        },
      );
    }

    // ── IPC transport ─────────────────────────────────────────────────────────
    let ipc_state = Rc::new(RefCell::new(None::<IpcHandlerRef>));
    let ipc_state_clone = ipc_state.clone();
    let env_copy = *env;
    // Weak, so an in-flight IPC message cannot keep a disposed window's native handle alive.
    let ipc_window = Arc::downgrade(window);

    let ipc_handler = move |req: Request<String>| {
      if drag_region_helpers && req.body() == DRAG_REGION_MESSAGE {
        if let Some(window) = ipc_window.upgrade() {
          let _ = window.drag_window();
        }
        return;
      }

      if drag_region_helpers && req.body() == TOGGLE_MAXIMIZE_MESSAGE {
        if let Some(window) = ipc_window.upgrade() {
          if let Some(maximized) = toggle_maximize_state(
            window.is_resizable(),
            || window.is_maximized(),
            || window.is_maximizable(),
          ) {
            window.set_maximized(maximized);
          }
        }
        return;
      }

      // Take a handle out of the cell rather than holding a borrow: the handler runs user
      // code, which may set or dispose the handler from inside this call.
      let handler = ipc_state_clone.borrow().clone();
      if let Some(func) = handler {
        let Ok(on_ipc_msg) = func.borrow_back(&env_copy) else {
          return;
        };

        let body = req.body().as_bytes().to_vec().into();
        let headers = req
          .headers()
          .iter()
          .map(|(k, v)| HeaderData {
            key: k.as_str().to_string(),
            value: v.to_str().ok().map(|s| s.to_string()),
          })
          .collect::<Vec<_>>();

        note_js_dispatch();
        let _ = on_ipc_msg.call(IpcMessage {
          body,
          headers,
          method: req.method().to_string(),
          uri: req.uri().to_string(),
        });
      }
    };

    webview = webview.with_ipc_handler(ipc_handler);

    let err = |e| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to create webview: {}", e),
      )
    };

    // On macOS we always use build_as_child so the webview becomes a subview of
    // Tao's native content view rather than replacing the NSWindow contentView.
    #[cfg(target_os = "macos")]
    let built = webview.build_as_child(window).map_err(err)?;

    #[cfg(gtk_unix)]
    let built = if options.child.unwrap_or(false) {
      // Keep existing child behavior for this experiment.
      webview.build_as_child(window).map_err(err)?
    } else {
      let container = window.default_vbox().ok_or_else(|| {
        napi::Error::new(
          napi::Status::GenericFailure,
          "Tao window has no default GTK container",
        )
      })?;

      webview.build_gtk(container).map_err(err)?
    };

    #[cfg(not(any(target_os = "macos", gtk_unix)))]
    let built = if options.child.unwrap_or(false) {
      webview.build_as_child(window).map_err(err)
    } else {
      webview.build(window).map_err(err)
    }?;

    Ok(Self {
      webview_inner: Rc::new(RefCell::new(Some(Rc::new(built)))),
      ipc_state,
      disposed: Rc::new(Cell::new(false)),
      #[cfg(target_os = "windows")]
      auto_normalize_load_url: options.auto_normalize_load_url.unwrap_or(true),
      #[cfg(target_os = "windows")]
      protocols: protocols
        .iter()
        .map(|protocol| protocol.name.clone())
        .collect(),
      #[cfg(target_os = "windows")]
      https_scheme_enabled: options.use_https_scheme.unwrap_or(false),
    })
  }

  #[napi(constructor)]
  pub fn new() -> Result<Self> {
    Err(napi::Error::new(
      napi::Status::GenericFailure,
      "Webview constructor is not directly supported",
    ))
  }

  #[napi]
  pub fn on_ipc_message(&mut self, handler: Option<FunctionRef<IpcMessage, ()>>) {
    *self.ipc_state.borrow_mut() = handler.map(Rc::new);
  }

  pub(crate) fn lifecycle_shared(&self) -> Rc<Cell<bool>> {
    Rc::clone(&self.disposed)
  }

  fn webview(&self) -> Ref<'_, Rc<wry::WebView>> {
    match Ref::filter_map(self.webview_inner.borrow(), Option::as_ref) {
      Ok(webview) => webview,
      Err(_) => panic!("Webview has been disposed"),
    }
  }

  #[napi]
  pub fn dispose(&mut self) {
    if self.disposed.replace(true) {
      return;
    }
    if let Some(webview) = self.webview_inner.borrow_mut().take() {
      let _ = webview.set_visible(false);
      defer_release(webview);
    }
    self.ipc_state.borrow_mut().take();
  }

  #[napi]
  pub fn is_disposed(&self) -> bool {
    self.disposed.get()
  }

  // ── expose() support ─────────────────────────────────────────────────────────

  /// Low-level method used by the JS `expose()` wrapper.
  ///
  /// Injects a page script that creates `window[name]` as an object with:
  /// - static values from `statics_json` (a JSON object string)
  /// - async function stubs for each name in `func_names`.
  ///
  /// The generated page calls are delivered through the generic IPC transport;
  /// the JavaScript wrapper owns namespace dispatch and Promise completion.
  #[napi(js_name = "_exposeInternal")]
  pub fn expose_internal(
    &mut self,
    name: String,
    statics_json: String,
    func_names: Vec<String>,
  ) -> Result<()> {
    // Generate the page-side bootstrap script.
    // We create window.__webviewjs__ once (idempotent) and then build the
    // namespace proxy for this specific `name`.
    let name_json = serde_json::to_string(&name)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))?;
    let funcs_json = serde_json::to_string(&func_names)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))?;

    let config_json = format!(
      r#"{{"name":{name},"statics":{statics},"funcs":{funcs}}}"#,
      name = name_json,
      statics = statics_json,
      funcs = funcs_json,
    );
    let script =
      include_str!("scripts/expose_script.js").replace(EXPOSE_CONFIG_PLACEHOLDER, &config_json);

    self
      .webview()
      .evaluate_script(&script)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  #[napi]
  pub fn print(&self) -> Result<()> {
    self.webview().print().map_err(|e| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to print: {}", e),
      )
    })
  }

  #[napi]
  pub fn zoom(&self, scale_factor: f64) -> Result<()> {
    self.webview().zoom(scale_factor).map_err(|e| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to zoom: {}", e),
      )
    })
  }

  /// Set the WebView2 color scheme. This is a no-op on platforms other than Windows.
  #[napi]
  pub fn set_theme(&self, theme: Theme) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
      use wry::WebViewExtWindows;

      let theme = match theme {
        Theme::Light => wry::Theme::Light,
        Theme::Dark => wry::Theme::Dark,
        Theme::System => wry::Theme::Auto,
      };

      self.webview().set_theme(theme).map_err(|error| {
        napi::Error::new(
          napi::Status::GenericFailure,
          format!("Failed to set webview theme: {error}"),
        )
      })?;
    }

    #[cfg(not(target_os = "windows"))]
    let _ = theme;

    Ok(())
  }

  #[napi]
  pub fn set_webview_visibility(&self, visible: bool) -> Result<()> {
    self.webview().set_visible(visible).map_err(|e| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to set webview visibility: {}", e),
      )
    })
  }

  #[napi]
  pub fn is_devtools_open(&self) -> bool {
    self.webview().is_devtools_open()
  }

  #[napi]
  pub fn open_devtools(&self) {
    self.webview().open_devtools();
  }

  #[napi]
  pub fn close_devtools(&self) {
    self.webview().close_devtools();
  }

  #[cfg(not(target_os = "windows"))]
  fn normalize_url(&self, url: String) -> String {
    url
  }

  #[cfg(target_os = "windows")]
  fn normalize_url(&self, url: String) -> String {
    if !self.auto_normalize_load_url {
      return url;
    }

    let Some((protocol, _)) = url.split_once("://") else {
      return url;
    };

    if !self.protocols.iter().any(|p| p == protocol) {
      return url;
    }

    let scheme = if self.https_scheme_enabled {
      "https"
    } else {
      "http"
    };

    // WebView2 doesn't reliably support custom protocols, so rewrite
    // registered schemes to HTTP(S) before loading.
    // See: https://github.com/MicrosoftEdge/WebView2Feedback/issues/73
    crate::custom_protocol_workaround::apply_uri_work_around(&url, scheme, protocol)
  }

  #[napi]
  pub fn load_url(&self, url: String) -> Result<()> {
    let url = self.normalize_url(url);

    self.webview().load_url(&url).map_err(|error| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to load URL: {error}"),
      )
    })
  }

  #[napi]
  pub fn load_html(&self, html: String) -> Result<()> {
    self.webview().load_html(&html).map_err(|e| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to load HTML: {}", e),
      )
    })
  }

  #[napi]
  pub fn evaluate_script(&self, js: String) -> Result<()> {
    self
      .webview()
      .evaluate_script(&js)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, format!("{}", e)))
  }

  #[napi]
  pub fn evaluate_script_with_callback(
    &self,
    js: String,
    callback: WebviewScriptThreadsafeFunction,
  ) -> Result<()> {
    self
      .webview()
      .evaluate_script_with_callback(&js, move |val| {
        callback.call(Ok(val), ThreadsafeFunctionCallMode::Blocking);
      })
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, format!("{}", e)))
  }

  #[napi]
  pub fn reload(&self) -> Result<()> {
    self.webview().reload().map_err(|e| {
      napi::Error::new(
        napi::Status::GenericFailure,
        format!("Failed to reload: {}", e),
      )
    })
  }

  /// Goes back to the previous page in the webview's history.
  #[napi]
  pub fn go_back(&self) -> Result<()> {
    self
      .webview()
      .go_back()
      .map_err(|e| history_error("go back", e))
  }

  /// Goes forward to the next page in the webview's history.
  #[napi]
  pub fn go_forward(&self) -> Result<()> {
    self
      .webview()
      .go_forward()
      .map_err(|e| history_error("go forward", e))
  }

  /// Whether the webview has a previous page to go back to.
  #[napi]
  pub fn can_go_back(&self) -> Result<bool> {
    self
      .webview()
      .can_go_back()
      .map_err(|e| history_error("check back history", e))
  }

  /// Whether the webview has a next page to go forward to.
  #[napi]
  pub fn can_go_forward(&self) -> Result<bool> {
    self
      .webview()
      .can_go_forward()
      .map_err(|e| history_error("check forward history", e))
  }

  // ── Navigation ───────────────────────────────────────────────────────────────

  /// The URL the webview is currently showing.
  #[napi]
  pub fn url(&self) -> Option<String> {
    self.webview().url().ok()
  }

  /// Webview width in logical pixels (same coordinate space as `set_bounds`).
  #[napi(getter)]
  pub fn width(&self) -> Option<f64> {
    self
      .webview()
      .bounds()
      .ok()
      .map(|r| r.size.to_logical::<f64>(1.0).width)
  }

  /// Webview height in logical pixels (same coordinate space as `set_bounds`).
  #[napi(getter)]
  pub fn height(&self) -> Option<f64> {
    self
      .webview()
      .bounds()
      .ok()
      .map(|r| r.size.to_logical::<f64>(1.0).height)
  }

  /// Webview x offset from the window's top-left corner, in logical pixels.
  #[napi(getter)]
  pub fn x(&self) -> Option<f64> {
    self
      .webview()
      .bounds()
      .ok()
      .map(|r| r.position.to_logical::<f64>(1.0).x)
  }

  /// Webview y offset from the window's top-left corner, in logical pixels.
  #[napi(getter)]
  pub fn y(&self) -> Option<f64> {
    self
      .webview()
      .bounds()
      .ok()
      .map(|r| r.position.to_logical::<f64>(1.0).y)
  }

  /// Load `url` with additional HTTP request headers.
  #[napi]
  pub fn load_url_with_headers(&self, url: String, headers: Vec<HeaderData>) -> Result<()> {
    let mut map = wry::http::HeaderMap::new();
    for h in headers {
      if let (Ok(name), Some(val)) = (h.key.parse::<wry::http::header::HeaderName>(), h.value) {
        if let Ok(v) = val.parse::<wry::http::header::HeaderValue>() {
          map.insert(name, v);
        }
      }
    }

    let url = self.normalize_url(url);

    self
      .webview()
      .load_url_with_headers(&url, map)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  // ── Cookies ──────────────────────────────────────────────────────────────────

  /// Return all cookies currently stored for `url`, or every cookie if `url`
  /// is `null` / `undefined`.
  #[napi]
  pub fn get_cookies(&self, url: Option<String>) -> Result<Vec<WebviewCookie>> {
    let raw = match url {
      Some(ref u) => self.webview().cookies_for_url(u),
      None => self.webview().cookies(),
    }
    .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))?;

    Ok(raw.into_iter().map(cookie_to_js).collect())
  }

  /// Store a cookie in the webview's session.
  #[napi]
  pub fn set_cookie(&self, cookie: WebviewCookie) -> Result<()> {
    let c = js_to_cookie(&cookie);
    self
      .webview()
      .set_cookie(&c)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  /// Delete a cookie by name.  `domain` and `path` narrow the match;
  /// omit them to delete across all domains/paths.
  #[napi]
  pub fn delete_cookie(
    &self,
    name: String,
    domain: Option<String>,
    path: Option<String>,
  ) -> Result<()> {
    let mut builder = wry::cookie::Cookie::build((name, String::new()));
    if let Some(d) = domain {
      builder = builder.domain(d);
    }
    if let Some(p) = path {
      builder = builder.path(p);
    }
    let c = builder.build();
    self
      .webview()
      .delete_cookie(&c)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  /// Erase all cookies, cache, local storage, and IndexedDB data.
  #[napi]
  pub fn clear_all_browsing_data(&self) -> Result<()> {
    self
      .webview()
      .clear_all_browsing_data()
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  // ── Appearance ───────────────────────────────────────────────────────────────

  /// Set the background colour shown before (or behind) page content.
  /// Values are 0-255.
  #[napi]
  pub fn set_background_color(&self, r: u8, g: u8, b: u8, a: u8) -> Result<()> {
    self
      .webview()
      .set_background_color((r, g, b, a))
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  // ── Bounds ───────────────────────────────────────────────────────────────────

  /// Return the webview's current bounds relative to the window, in logical
  /// pixels.
  #[napi]
  pub fn get_bounds(&self) -> Option<WebviewBounds> {
    self.webview().bounds().ok().map(|r| {
      let pos = r.position.to_logical::<f64>(1.0);
      let size = r.size.to_logical::<f64>(1.0);
      WebviewBounds {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
      }
    })
  }

  /// Reposition and resize the webview within its window.
  #[napi]
  pub fn set_bounds(&self, bounds: WebviewBounds) -> Result<()> {
    let rect = Rect {
      position: dpi::LogicalPosition::new(bounds.x, bounds.y).into(),
      size: dpi::LogicalSize::new(bounds.width, bounds.height).into(),
    };
    self
      .webview()
      .set_bounds(rect)
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  // ── Focus ─────────────────────────────────────────────────────────────────────

  /// Give keyboard focus to the webview content area.
  #[napi]
  pub fn focus(&self) -> Result<()> {
    self
      .webview()
      .focus()
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }

  /// Return focus to the parent/host window.
  #[napi]
  pub fn focus_parent(&self) -> Result<()> {
    self
      .webview()
      .focus_parent()
      .map_err(|e| napi::Error::new(napi::Status::GenericFailure, e.to_string()))
  }
}

// ── Cookie helpers ────────────────────────────────────────────────────────────

fn cookie_to_js(c: wry::cookie::Cookie<'static>) -> WebviewCookie {
  WebviewCookie {
    name: c.name().to_string(),
    value: c.value().to_string(),
    domain: c.domain().map(str::to_string),
    path: c.path().map(str::to_string),
    http_only: c.http_only(),
    secure: c.secure(),
    same_site: c.same_site().map(|ss| match ss {
      wry::cookie::SameSite::Strict => "strict".to_string(),
      wry::cookie::SameSite::Lax => "lax".to_string(),
      wry::cookie::SameSite::None => "none".to_string(),
    }),
  }
}

fn js_to_cookie(c: &WebviewCookie) -> wry::cookie::Cookie<'static> {
  let mut builder = wry::cookie::Cookie::build((c.name.clone(), c.value.clone()));
  if let Some(ref d) = c.domain {
    builder = builder.domain(d.clone());
  }
  if let Some(ref p) = c.path {
    builder = builder.path(p.clone());
  }
  if let Some(ho) = c.http_only {
    builder = builder.http_only(ho);
  }
  if let Some(sec) = c.secure {
    builder = builder.secure(sec);
  }
  if let Some(ref ss) = c.same_site {
    let same_site = match ss.to_lowercase().as_str() {
      "strict" => wry::cookie::SameSite::Strict,
      "none" => wry::cookie::SameSite::None,
      _ => wry::cookie::SameSite::Lax,
    };
    builder = builder.same_site(same_site);
  }
  builder.build()
}

fn history_error(action: &str, error: wry::Error) -> napi::Error {
  napi::Error::new(
    napi::Status::GenericFailure,
    format!("Failed to {action}: {error}"),
  )
}

#[cfg(test)]
mod permission_tests {
  use super::{permission_kind_to_js, permission_response_to_wry};
  use crate::types::{WebviewPermissionKind, WebviewPermissionResponse};

  #[test]
  fn permission_kinds_keep_their_meaning() {
    let kinds = [
      (wry::PermissionKind::Camera, WebviewPermissionKind::Camera),
      (
        wry::PermissionKind::Microphone,
        WebviewPermissionKind::Microphone,
      ),
      (
        wry::PermissionKind::ClipboardRead,
        WebviewPermissionKind::ClipboardRead,
      ),
      (wry::PermissionKind::Other, WebviewPermissionKind::Other),
    ];

    for (native, expected) in kinds {
      assert_eq!(permission_kind_to_js(native), expected);
    }
  }

  #[test]
  fn permission_responses_map_to_wry() {
    let responses = [
      (
        WebviewPermissionResponse::Allow,
        wry::PermissionResponse::Allow,
      ),
      (
        WebviewPermissionResponse::Deny,
        wry::PermissionResponse::Deny,
      ),
      (
        WebviewPermissionResponse::Default,
        wry::PermissionResponse::Default,
      ),
    ];

    for (response, expected) in responses {
      assert_eq!(permission_response_to_wry(response), expected);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::{new_window_response, NewWindowResponse};

  #[test]
  fn new_window_requires_both_navigation_and_popup_handlers_to_allow() {
    for (navigation_allowed, request_allowed, should_allow) in [
      (true, true, true),
      (true, false, false),
      (false, true, false),
      (false, false, false),
    ] {
      let response = new_window_response(navigation_allowed, request_allowed);
      assert_eq!(matches!(response, NewWindowResponse::Allow), should_allow);
    }
  }
}

#[cfg(test)]
mod maximize_toggle_tests {
  use super::toggle_maximize_state;

  #[test]
  fn maximize_toggle_requires_resizable_and_maximizable_window() {
    assert_eq!(
      toggle_maximize_state(
        false,
        || panic!("must not query maximized state"),
        || panic!("must not query maximizable state"),
      ),
      None,
    );
    assert_eq!(
      toggle_maximize_state(true, || true, || panic!("already maximized")),
      Some(false),
    );
    assert_eq!(toggle_maximize_state(true, || false, || false), None);
    assert_eq!(toggle_maximize_state(true, || false, || true), Some(true));
  }
}

#[cfg(test)]
mod drag_drop_tests {
  use super::{drag_drop_event_payload, should_register_native_file_drop};
  use crate::types::WebviewOptions;
  use std::path::PathBuf;
  use wry::DragDropEvent;

  #[test]
  fn native_file_drop_is_opt_in() {
    assert!(!should_register_native_file_drop(None));
    assert!(!should_register_native_file_drop(Some(false)));
    assert!(should_register_native_file_drop(Some(true)));
    assert_eq!(WebviewOptions::default().native_file_drop, Some(false));
  }

  #[test]
  fn drag_enter_preserves_paths_and_position() {
    let payload = drag_drop_event_payload(DragDropEvent::Enter {
      paths: vec![PathBuf::from("/tmp/one.txt"), PathBuf::from("/tmp/folder")],
      position: (23, 41),
    })
    .expect("known Wry event");

    assert_eq!(payload.event, "drag-enter");
    assert_eq!(
      payload.paths,
      Some(vec!["/tmp/one.txt".to_owned(), "/tmp/folder".to_owned()])
    );
    let position = payload.position.expect("drag position");
    assert_eq!((position.x, position.y), (23.0, 41.0));
  }

  #[test]
  fn drag_over_has_position_and_no_paths() {
    let payload =
      drag_drop_event_payload(DragDropEvent::Over { position: (7, 11) }).expect("known Wry event");

    assert_eq!(payload.event, "drag-over");
    assert!(payload.paths.is_none());
    let position = payload.position.expect("drag position");
    assert_eq!((position.x, position.y), (7.0, 11.0));
  }

  #[test]
  fn drag_drop_preserves_all_paths_and_position() {
    let payload = drag_drop_event_payload(DragDropEvent::Drop {
      paths: vec![
        PathBuf::from("/tmp/folder"),
        PathBuf::from("/tmp/another.txt"),
      ],
      position: (101, 202),
    })
    .expect("known Wry event");

    assert_eq!(payload.event, "drag-drop");
    assert_eq!(
      payload.paths,
      Some(vec![
        "/tmp/folder".to_owned(),
        "/tmp/another.txt".to_owned()
      ])
    );
    let position = payload.position.expect("drop position");
    assert_eq!((position.x, position.y), (101.0, 202.0));
  }

  #[test]
  fn drag_leave_has_no_paths_or_position() {
    let payload = drag_drop_event_payload(DragDropEvent::Leave).expect("known Wry event");

    assert_eq!(payload.event, "drag-leave");
    assert!(payload.paths.is_none());
    assert!(payload.position.is_none());
  }
}
