use napi::bindgen_prelude::{BigInt, Buffer};
use napi_derive::napi;

#[napi]
pub enum WindowCommand {
  Close,
  Show,
  Hide,
}

#[napi]
pub enum IosValidOrientations {
  LandscapeAndPortrait,
  Landscape,
  Portrait,
}

#[napi(object)]
pub struct TrayIconImage {
  pub data: Buffer,
  pub width: Option<u32>,
  pub height: Option<u32>,
}

#[napi(object)]
pub struct TrayIconOptions {
  pub id: Option<String>,
  pub icon: Option<TrayIconImage>,
  pub tooltip: Option<String>,
  pub title: Option<String>,
  pub menu: Option<MenuOptions>,
  pub icon_is_template: Option<bool>,
  pub menu_on_left_click: Option<bool>,
  pub menu_on_right_click: Option<bool>,
}

#[napi(object)]
pub struct TrayRect {
  pub x: f64,
  pub y: f64,
  pub width: u32,
  pub height: u32,
}

#[napi(object)]
pub struct TrayEventPayload {
  pub event: String,
  pub id: String,
  pub x: f64,
  pub y: f64,
  pub rect: TrayRect,
  pub button: Option<String>,
  pub button_state: Option<String>,
}

#[napi(object)]
pub struct AndroidContentRect {
  pub left: u32,
  pub top: u32,
  pub right: u32,
  pub bottom: u32,
}

#[napi]
pub enum WebviewApplicationEvent {
  WindowCloseRequested,
  ApplicationCloseRequested,
  CustomMenuClick,
  Ready,
}

impl WebviewApplicationEvent {
  pub(crate) fn name(&self) -> &'static str {
    match self {
      Self::WindowCloseRequested => "window-close-requested",
      Self::ApplicationCloseRequested => "application-close-requested",
      Self::CustomMenuClick => "custom-menu-click",
      Self::Ready => "ready",
    }
  }
}

#[napi]
pub enum WindowEventType {
  Moved,
  Resized,
  CloseRequested,
  Focused,
  Blurred,
  MouseEnter,
  MouseLeave,
  MouseMove,
  MouseDown,
  MouseUp,
  Scroll,
  KeyDown,
  KeyUp,
  FileDrop,
  FileHover,
  FileHoverCancelled,
  ScaleFactorChanged,
  ThemeChanged,
  Ime,
  Touch,
}

impl WindowEventType {
  pub(crate) fn name(&self) -> &'static str {
    match self {
      Self::Moved => "move",
      Self::Resized => "resize",
      Self::CloseRequested => "close",
      Self::Focused => "focus",
      Self::Blurred => "blur",
      Self::MouseEnter => "mouse-enter",
      Self::MouseLeave => "mouse-leave",
      Self::MouseMove => "mouse-move",
      Self::MouseDown => "mouse-down",
      Self::MouseUp => "mouse-up",
      Self::Scroll => "scroll",
      Self::KeyDown => "key-down",
      Self::KeyUp => "key-up",
      Self::FileDrop => "file-drop",
      Self::FileHover => "file-hover",
      Self::FileHoverCancelled => "file-hover-cancelled",
      Self::ScaleFactorChanged => "scale-factor-changed",
      Self::ThemeChanged => "theme-changed",
      Self::Ime => "ime",
      Self::Touch => "touch",
    }
  }
}

#[napi(object)]
pub struct WindowEventPayload {
  pub event: String,
  /// Physical x position (cursor or window).
  pub x: Option<f64>,
  /// Physical y position (cursor or window).
  pub y: Option<f64>,
  /// Physical width (resize event).
  pub width: Option<u32>,
  /// Physical height (resize event).
  pub height: Option<u32>,
  /// Mouse button index: 0=left, 1=middle, 2=right.
  pub button: Option<u32>,
  /// Horizontal scroll delta (pixels).
  pub delta_x: Option<f64>,
  /// Vertical scroll delta (pixels).
  pub delta_y: Option<f64>,
  /// Logical key name (DOM KeyboardEvent.key, e.g. "a", "Enter", "ArrowLeft").
  pub key: Option<String>,
  /// Physical key code (DOM KeyboardEvent.code, e.g. "KeyA", "ArrowLeft").
  pub code: Option<String>,
  /// Modifier bitmask: 1=Shift, 2=Ctrl, 4=Alt, 8=Meta/Super/Command.
  pub modifiers: Option<u32>,
  /// Whether this key event is a repeat from holding the key down.
  pub is_repeat: Option<bool>,
  /// File paths for FileDrop / FileHover events.
  pub files: Option<Vec<String>>,
  /// DPI scale factor for ScaleFactorChanged events.
  pub scale_factor: Option<f64>,
  /// Text for Ime events (preedit string or committed text);
  /// "light" or "dark" for ThemeChanged events.
  pub text: Option<String>,
  /// Touch point identifier (cast from u64) for Touch events.
  pub touch_id: Option<f64>,
  /// Phase string: "started"/"moved"/"ended"/"cancelled" for Touch;
  /// "enabled"/"preedit"/"commit"/"disabled" for Ime events.
  pub phase: Option<String>,
}

#[napi(object)]
pub struct CustomMenuEvent {
  pub id: String,
  pub window_id: u32,
}

#[napi(object)]
#[derive(Clone)]
pub struct MenuItemOptions {
  pub id: Option<String>,
  pub label: Option<String>,
  pub enabled: Option<bool>,
  pub accelerator: Option<String>,
  pub submenu: Option<MenuOptions>,
  pub role: Option<String>,
}

#[napi(object)]
#[derive(Clone)]
pub struct MenuOptions {
  pub items: Vec<MenuItemOptions>,
}

#[napi(object)]
pub struct HeaderData {
  pub key: String,
  pub value: Option<String>,
}

#[napi(object)]
pub struct IpcMessage {
  pub body: Buffer,
  pub method: String,
  pub headers: Vec<HeaderData>,
  pub uri: String,
}

/// Kept for backward compat; no longer used internally.
#[napi(js_name = "ControlFlow")]
pub enum JsControlFlow {
  Poll,
  Wait,
  WaitUntil,
  Exit,
  ExitWithCode,
}

#[napi(object)]
pub struct ApplicationOptions {
  pub control_flow: Option<JsControlFlow>,
  pub wait_time: Option<i32>,
  pub exit_code: Option<i32>,
  /// macOS: whether the application activates itself, taking focus from the frontmost application, when the event
  /// loop starts (default: true). Set to false for windows that should appear without stealing focus.
  pub activate_ignoring_other_apps: Option<bool>,
}

#[napi(object)]
pub struct ApplicationEvent {
  pub event: String,
  pub custom_menu_event: Option<CustomMenuEvent>,
}

#[napi(object)]
pub struct ApplicationRunOptions {
  /// The interval in milliseconds to poll for events when the pump runs on a timer. Defaults
  /// to 16 (60 FPS). Ignored where the pump runs from Node.js's event loop.
  pub interval: Option<u32>,
  /** Whether to keep the event loop alive. Defaults to true. */
  pub ref_: Option<bool>,
  /// How the pump is scheduled. `"auto"` (the default) runs it from Node.js's event loop where
  /// supported and falls back to the timer elsewhere. `"native"` requires that integration and
  /// throws without it. `"timer"` always polls on the timer. Read by the JavaScript layer.
  #[napi(ts_type = "'auto' | 'native' | 'timer'")]
  pub event_loop: Option<String>,
}

// ── browser_window types ──────────────────────────────────────────────────────

#[napi]
pub enum FullscreenType {
  Exclusive,
  Borderless,
}

#[napi(object)]
pub struct Dimensions {
  pub width: u32,
  pub height: u32,
}

#[napi(object)]
pub struct Position {
  pub x: i32,
  pub y: i32,
}

#[napi(object, js_name = "VideoMode")]
pub struct JsVideoMode {
  pub size: Dimensions,
  pub bit_depth: u16,
  pub refresh_rate: u16,
}

#[napi(object)]
pub struct Monitor {
  pub name: Option<String>,
  pub scale_factor: f64,
  pub size: Dimensions,
  pub position: Position,
  pub video_modes: Vec<JsVideoMode>,
}

#[napi(js_name = "ProgressBarState")]
pub enum JsProgressBarState {
  None,
  Normal,
  Indeterminate,
  Paused,
  Error,
}

#[napi(object)]
pub struct JsProgressBar {
  pub state: Option<JsProgressBarState>,
  pub progress: Option<u32>,
}

/// Cursor shape passed to [`BrowserWindow::set_cursor`].
#[napi]
pub enum CursorType {
  Default,
  Crosshair,
  Hand,
  Arrow,
  Move,
  Text,
  Wait,
  Help,
  Progress,
  NotAllowed,
  ContextMenu,
  Cell,
  VerticalText,
  Alias,
  Copy,
  NoDrop,
  Grab,
  Grabbing,
  ZoomIn,
  ZoomOut,
  ResizeEast,
  ResizeNorth,
  ResizeNorthEast,
  ResizeNorthWest,
  ResizeSouth,
  ResizeSouthEast,
  ResizeSouthWest,
  ResizeWest,
  ResizeEastWest,
  ResizeNorthSouth,
  ResizeNorthEastSouthWest,
  ResizeNorthWestSouthEast,
  ResizeColumn,
  ResizeRow,
  AllScroll,
}

#[napi(object)]
pub struct BrowserWindowOptions {
  pub menu: Option<MenuOptions>,
  pub show_menu: Option<bool>,
  pub resizable: Option<bool>,
  pub title: Option<String>,
  pub logical: Option<bool>,
  pub width: Option<f64>,
  pub height: Option<f64>,
  pub x: Option<f64>,
  pub y: Option<f64>,
  pub content_protection: Option<bool>,
  pub always_on_top: Option<bool>,
  pub always_on_bottom: Option<bool>,
  pub visible: Option<bool>,
  pub decorations: Option<bool>,
  pub visible_on_all_workspaces: Option<bool>,
  pub maximized: Option<bool>,
  pub maximizable: Option<bool>,
  pub minimizable: Option<bool>,
  pub focused: Option<bool>,
  pub transparent: Option<bool>,
  pub fullscreen: Option<FullscreenType>,
  pub windows_owner_window: Option<BigInt>,
  pub windows_taskbar_icon: Option<TrayIconImage>,
  pub windows_no_redirection_bitmap: Option<bool>,
  pub windows_drag_and_drop: Option<bool>,
  pub windows_skip_taskbar: Option<bool>,
  pub windows_class_name: Option<String>,
  pub windows_undecorated_shadow: Option<bool>,
  pub macos_movable_by_window_background: Option<bool>,
  pub macos_titlebar_transparent: Option<bool>,
  pub macos_title_hidden: Option<bool>,
  pub macos_titlebar_hidden: Option<bool>,
  pub macos_titlebar_buttons_hidden: Option<bool>,
  pub macos_fullsize_content_view: Option<bool>,
  pub macos_disallow_hidpi: Option<bool>,
  pub macos_has_shadow: Option<bool>,
  /// macOS: the window level (`NSWindowLevel`), e.g. 3 for floating or 25 for the status bar level. Applied after
  /// `alwaysOnTop`.
  pub macos_window_level: Option<i32>,
  pub macos_tabbing_identifier: Option<String>,
  pub ios_scale_factor: Option<f64>,
  pub ios_valid_orientations: Option<IosValidOrientations>,
  pub ios_prefers_home_indicator_hidden: Option<bool>,
  pub ios_deferred_system_gesture_edges: Option<u8>,
  pub ios_prefers_status_bar_hidden: Option<bool>,
}

#[napi(object)]
pub struct FileDialogOptions {
  pub multiple: Option<bool>,
  pub title: Option<String>,
  pub default_path: Option<String>,
  pub filters: Option<Vec<FileFilter>>,
}

#[napi(object)]
pub struct FileFilter {
  pub name: String,
  pub extensions: Vec<String>,
}

// ── webview types ─────────────────────────────────────────────────────────────

#[napi]
pub enum Theme {
  Light,
  Dark,
  System,
}

/// Incoming request delivered to a custom-protocol handler.
#[napi(object)]
pub struct CustomProtocolRequest {
  pub url: String,
  pub method: String,
  pub headers: Vec<HeaderData>,
  pub body: Option<Buffer>,
}

/// Native request payload delivered to the JavaScript custom-protocol bridge.
#[napi(object)]
pub struct ProtocolRequest {
  /// Request ID allocated by the owning BrowserWindow.
  pub id: u32,
  pub url: String,
  pub method: String,
  pub headers: Vec<HeaderData>,
  pub body: Buffer,
}

/// Response returned by a custom-protocol handler.
#[napi(object)]
pub struct CustomProtocolResponse {
  /// HTTP status code.  Defaults to 200.
  pub status_code: Option<u16>,
  /// Extra response headers (e.g. `[{ key: "Cache-Control", value: "no-store" }]`).
  pub headers: Option<Vec<HeaderData>>,
  /// Response body bytes.
  pub body: Buffer,
  /// MIME type (e.g. `"text/html"`, `"application/javascript"`).
  pub mime_type: Option<String>,
}

/// Legacy expose callback shape retained for generated type compatibility.
/// The current expose bridge uses [`IpcMessage`] and dispatches in JavaScript.
#[napi(object)]
pub struct ExposeCallData {
  pub ns: String,
  pub method: String,
  pub id: f64,
  pub args_json: String,
}

#[napi(object)]
pub struct WebviewCookie {
  pub name: String,
  pub value: String,
  pub domain: Option<String>,
  pub path: Option<String>,
  pub http_only: Option<bool>,
  pub secure: Option<bool>,
  /// `"strict"`, `"lax"`, or `"none"`.
  pub same_site: Option<String>,
}

#[napi(object)]
pub struct WebviewBounds {
  pub x: f64,
  pub y: f64,
  pub width: f64,
  pub height: f64,
}

/// Event types fired by a Webview and surfaced as EventEmitter events in JS.
#[napi]
#[derive(Default)]
pub enum WebviewEventType {
  #[default]
  PageLoadStarted,
  PageLoadFinished,
  TitleChanged,
  DownloadStarted,
  DownloadCompleted,
  NavigationStarted,
  /// Fired when a page attempts to open a new browser window
  /// (`window.open`, `target="_blank"`, etc.).
  NewWindowRequested,
  DragEnter,
  DragOver,
  DragDrop,
  DragLeave,
}

impl WebviewEventType {
  pub(crate) fn name(&self) -> &'static str {
    match self {
      Self::PageLoadStarted => "page-load-started",
      Self::PageLoadFinished => "page-load-finished",
      Self::TitleChanged => "title-changed",
      Self::DownloadStarted => "download-started",
      Self::DownloadCompleted => "download-completed",
      Self::NavigationStarted => "navigation",
      Self::NewWindowRequested => "new-window",
      Self::DragEnter => "drag-enter",
      Self::DragOver => "drag-over",
      Self::DragDrop => "drag-drop",
      Self::DragLeave => "drag-leave",
    }
  }
}

/// Payload delivered to the webview event dispatch callback.
#[napi(object)]
#[derive(Clone, Default)]
pub struct WebviewEventPayload {
  pub event: String,
  /// URL associated with the event (navigation, page load, download).
  pub url: Option<String>,
  /// Requested browsing context for navigation and new-window events.
  pub target: Option<String>,
  /// Browser-provided size and position hints for a new-window request.
  pub window_features: Option<WebviewNewWindowFeatures>,
  /// Document title for `TitleChanged` events.
  pub title: Option<String>,
  /// Download success flag for `DownloadCompleted` events.
  pub success: Option<bool>,
  /// Paths for native webview drag-enter and drag-drop events.
  pub paths: Option<Vec<String>>,
  /// Drag position relative to the webview's top-left corner.
  pub position: Option<WebviewWindowPosition>,
}

/// Optional size and position hints supplied for a new-window request.
#[napi(object)]
#[derive(Clone, Default)]
pub struct WebviewNewWindowFeatures {
  pub size: Option<WebviewWindowSize>,
  pub position: Option<WebviewWindowPosition>,
}

#[napi(object)]
#[derive(Clone, Default)]
pub struct WebviewWindowSize {
  pub width: f64,
  pub height: f64,
}

#[napi(object)]
#[derive(Clone, Default)]
pub struct WebviewWindowPosition {
  pub x: f64,
  pub y: f64,
}

#[napi(object)]
pub struct WebviewOptions {
  pub url: Option<String>,
  pub html: Option<String>,
  pub width: Option<f64>,
  pub height: Option<f64>,
  pub x: Option<f64>,
  pub y: Option<f64>,
  pub enable_devtools: Option<bool>,
  pub incognito: Option<bool>,
  pub user_agent: Option<String>,
  pub child: Option<bool>,
  pub preload: Option<String>,
  pub transparent: Option<bool>,
  pub theme: Option<Theme>,
  pub hotkeys_zoom: Option<bool>,
  pub clipboard: Option<bool>,
  pub autoplay: Option<bool>,
  pub back_forward_navigation_gestures: Option<bool>,
  /// Custom name for the IPC global injected by wry (default: `"ipc"`).
  pub ipc_name: Option<String>,
  /// Whether to automatically normalize URL passed to `loadUrl` or `loadUrlWithHeaders` on windows (default: true).
  pub auto_normalize_load_url: Option<bool>,
  /// Determines whether the custom protocols should use `https://<scheme>.path/to/page` instead of the default `http://<scheme>.path/to/page`.
  /// Using a http scheme will allow mixed content when trying to fetch http endpoints and is therefore less secure but will match the behavior
  /// of the `<scheme>://path/to/page` protocols used on macOS and Linux.
  pub use_https_scheme: Option<bool>,
  /// Whether to inject the drag support: the helper that starts a native window drag from elements marked with `data-webview-drag-region`, and `window.webviewjs.startDragging()` (default: true).
  pub enable_drag_region_helpers: Option<bool>,
  /// Whether to receive native file drag-and-drop events on this webview (default: false).
  pub native_file_drop: Option<bool>,
  /// macOS: whether a click on an inactive window also reaches the page, instead of only activating the window
  /// (default: false).
  pub accept_first_mouse: Option<bool>,
  /// Windows / Linux: whether the webview takes keyboard focus when it is created (default: true). With `focused:
  /// false` on the window as well, the window appears without taking focus.
  pub focused: Option<bool>,
  /// Windows: the WebView2 profile to use. Webviews with different profile names keep separate cookies, storage
  /// and cache. Names may contain letters, digits, `.`, `_`, `-` and spaces, up to 64 characters. Ignored on other
  /// platforms.
  pub profile_name: Option<String>,
}

/// A permission that a page asks for, such as camera or microphone access.
#[napi(string_enum = "kebab-case")]
#[derive(Debug, PartialEq, Eq)]
pub enum WebviewPermissionKind {
  Microphone,
  Camera,
  Geolocation,
  Notifications,
  ClipboardRead,
  DisplayCapture,
  Midi,
  Sensors,
  MediaKeySystemAccess,
  LocalFonts,
  WindowManagement,
  PointerLock,
  AutomaticDownloads,
  FileSystemAccess,
  Autoplay,
  Other,
}

/// How to answer a page's permission request.
#[napi(string_enum = "lowercase")]
#[derive(Debug, PartialEq, Eq)]
pub enum WebviewPermissionResponse {
  /// Grant the permission.
  Allow,
  /// Deny the permission.
  Deny,
  /// Let the platform decide. Windows and macOS continue their usual permission flow; Linux denies the request.
  Default,
}
