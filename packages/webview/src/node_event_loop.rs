//! Drives the native event pump from the host's libuv loop instead of a JavaScript timer.
//!
//! On macOS, Node.js blocks its main thread in libuv's poll, and AppKit only notices its own events while
//! the main run loop waits. Neither loop can wait on the other's wake sources directly, so the
//! GUI loop becomes the place where the thread sleeps:
//!
//! - A `uv_prepare` handle runs just before libuv would poll. It reads `uv_backend_timeout()`
//!   and calls JavaScript, which pumps native events with that timeout. The pump sleeps in the
//!   main run loop, where AppKit and WebKit wake it, and returns once it has called JavaScript,
//!   libuv's backend file descriptor is readable, or the timeout passes.
//! - An unreferenced `uv_idle` handle is active from the end of that callback until the next
//!   one starts. Active idle handles make libuv poll with a zero timeout, so libuv never sleeps
//!   on its own and the pump stays the only blocking point.
//!
//! On other platforms Tao's existing pump is non-blocking. A repeating native libuv timer
//! invokes it at 16 ms intervals, without creating a JavaScript timer. In particular, Windows'
//! IOCP backend has no pollable backend file descriptor to watch from the GUI loop.
//!
//! This never calls `uv_run`, so libuv is not re-entered. Calls go through `napi_make_callback`,
//! which drains `process.nextTick` callbacks and microtasks when it returns, as it does for
//! Node's own handles.
//!
//! libuv functions are looked up in the host process at runtime instead of being linked, so the
//! addon still loads in hosts that do not export them.

use std::cell::Cell;

use napi::bindgen_prelude::*;
use napi_derive::napi;

thread_local! {
  static JS_DISPATCHED: Cell<bool> = const { Cell::new(false) };
  #[cfg(target_os = "macos")]
  static BACKEND_READY: Cell<bool> = const { Cell::new(false) };
}

/// Records that native code called into JavaScript during the current pump.
///
/// JavaScript can queue microtasks, timers or immediates that the pump's timeout does not cover,
/// so a pump that dispatched to JavaScript must return instead of sleeping.
pub(crate) fn note_js_dispatch() {
  JS_DISPATCHED.with(|dispatched| dispatched.set(true));
}

/// Whether the current pump must return at its next idle point instead of sleeping, because it
/// called into JavaScript or libuv has I/O ready.
#[cfg(target_os = "macos")]
pub(crate) fn pump_should_return() -> bool {
  JS_DISPATCHED.with(Cell::get) || BACKEND_READY.with(Cell::get)
}

/// Clears the JavaScript dispatch record at the start of a pump.
pub(crate) fn clear_js_dispatch() {
  JS_DISPATCHED.with(|dispatched| dispatched.set(false));
}

/// Connects the native event pump to the libuv loop of the current Node.js environment.
///
/// The callback receives the longest time in milliseconds the pump may sleep before libuv has
/// work, or `Infinity` when only an external event can produce work.
///
/// Internal to the JavaScript layer, which is why the exported name starts with an underscore.
#[napi(js_name = "_NodeEventLoop")]
pub struct NodeEventLoop {
  integration: std::rc::Rc<platform::Integration>,
}

#[napi]
impl NodeEventLoop {
  /// Whether this platform and host process support native event loop integration.
  #[napi]
  pub fn is_supported() -> bool {
    platform::Uv::get().is_some()
  }

  #[napi(constructor)]
  pub fn new(env: Env, on_prepare: Function<f64, ()>, keep_alive: bool) -> Result<Self> {
    let integration = platform::Integration::start(env, on_prepare, keep_alive)?;
    Ok(Self { integration })
  }

  /// Whether the integration keeps the Node.js process alive while it is open.
  #[napi]
  pub fn set_keep_alive(&self, keep_alive: bool) {
    self.integration.set_keep_alive(keep_alive);
  }

  /// Stops calling the callback and releases the libuv handles. Further calls do nothing.
  #[napi]
  pub fn close(&self) {
    self.integration.close();
  }
}

impl Drop for NodeEventLoop {
  fn drop(&mut self) {
    self.integration.close();
  }
}

mod platform {
  #[cfg(target_os = "macos")]
  use std::cell::RefCell;
  use std::{
    alloc::{self, Layout},
    cell::Cell,
    ffi::{c_int, c_void, CStr},
    ptr,
    rc::Rc,
    sync::OnceLock,
  };

  use napi::{bindgen_prelude::*, check_status, sys, JsValue};

  type UvHandle = c_void;
  type UvLoop = sys::uv_loop_s;
  type UvCallback = unsafe extern "C" fn(handle: *mut UvHandle);

  // Values of libuv's public `uv_handle_type` enumeration.
  #[cfg(target_os = "macos")]
  const UV_IDLE: c_int = 6;
  #[cfg(target_os = "macos")]
  const PUMP_HANDLE_TYPE: c_int = 9; // UV_PREPARE
  #[cfg(not(target_os = "macos"))]
  const PUMP_HANDLE_TYPE: c_int = 13; // UV_TIMER
  #[cfg(not(target_os = "macos"))]
  const POLL_INTERVAL_MS: u64 = 16;

  #[cfg(unix)]
  fn resolve_uv() -> Option<Uv> {
    Uv::resolve(|symbol| {
      // SAFETY: RTLD_DEFAULT searches the host's exported symbols.
      let address = unsafe { libc::dlsym(libc::RTLD_DEFAULT, symbol.as_ptr()) };
      (!address.is_null()).then_some(address)
    })
  }

  #[cfg(windows)]
  fn resolve_uv() -> Option<Uv> {
    use windows_sys::Win32::{
      Foundation::HMODULE,
      System::{
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        ProcessStatus::K32EnumProcessModules,
        Threading::GetCurrentProcess,
      },
    };

    // The executable is first (official Node builds export libuv from node.exe).
    // Embedded hosts can also export the functions from a loaded DLL. Resolve the entire
    // table from one image instead of mixing functions from different libuv builds.
    let resolve = |module: HMODULE| {
      if module == 0 {
        return None;
      }
      Uv::resolve(|symbol| unsafe {
        GetProcAddress(module, symbol.as_ptr().cast()).map(|address| address as *mut c_void)
      })
    };
    if let Some(uv) = resolve(unsafe { GetModuleHandleW(ptr::null()) }) {
      return Some(uv);
    }

    let mut modules: Vec<HMODULE> = vec![0; 64];
    loop {
      let mut needed = 0;
      let bytes = u32::try_from(modules.len() * std::mem::size_of::<HMODULE>()).ok()?;
      // SAFETY: The buffer is writable for `bytes` bytes and belongs to this process.
      if unsafe {
        K32EnumProcessModules(
          GetCurrentProcess(),
          modules.as_mut_ptr(),
          bytes,
          &mut needed,
        )
      } == 0
      {
        return None;
      }
      let count = needed as usize / std::mem::size_of::<HMODULE>();
      if count <= modules.len() {
        return modules[..count].iter().copied().find_map(resolve);
      }
      modules.resize(count, 0);
    }
  }

  #[cfg(not(any(unix, windows)))]
  fn resolve_uv() -> Option<Uv> {
    None
  }

  /// Declares the table of libuv functions and a resolver that fills it from the host process.
  macro_rules! uv_functions {
    ($($(#[$meta:meta])* $field:ident = $symbol:literal: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
      /// libuv functions exported by the host executable.
      pub(super) struct Uv {
        $($(#[$meta])* $field: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
      }

      impl Uv {
        fn resolve(lookup: impl Fn(&CStr) -> Option<*mut c_void>) -> Option<Uv> {
          Some(Uv {
            $($(#[$meta])* $field: {
              let address = lookup($symbol)?;
              // SAFETY: The address is the libuv function of this name, whose C signature
              // matches the declared type. libuv keeps these signatures stable across 1.x.
              unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($argument),*) $(-> $result)?>(
                  address,
                )
              }
            },)*
          })
        }
      }
    };
  }

  uv_functions! {
    handle_size = c"uv_handle_size": fn(c_int) -> usize;
    handle_set_data = c"uv_handle_set_data": fn(*mut UvHandle, *mut c_void);
    handle_get_data = c"uv_handle_get_data": fn(*const UvHandle) -> *mut c_void;
    #[cfg(target_os = "macos")]
    pump_init = c"uv_prepare_init": fn(*mut UvLoop, *mut UvHandle) -> c_int;
    #[cfg(target_os = "macos")]
    prepare_start = c"uv_prepare_start": fn(*mut UvHandle, UvCallback) -> c_int;
    #[cfg(target_os = "macos")]
    pump_stop = c"uv_prepare_stop": fn(*mut UvHandle) -> c_int;
    #[cfg(target_os = "macos")]
    idle_init = c"uv_idle_init": fn(*mut UvLoop, *mut UvHandle) -> c_int;
    #[cfg(target_os = "macos")]
    idle_start = c"uv_idle_start": fn(*mut UvHandle, UvCallback) -> c_int;
    #[cfg(target_os = "macos")]
    idle_stop = c"uv_idle_stop": fn(*mut UvHandle) -> c_int;
    #[cfg(not(target_os = "macos"))]
    pump_init = c"uv_timer_init": fn(*mut UvLoop, *mut UvHandle) -> c_int;
    #[cfg(not(target_os = "macos"))]
    timer_start = c"uv_timer_start": fn(*mut UvHandle, UvCallback, u64, u64) -> c_int;
    #[cfg(not(target_os = "macos"))]
    pump_stop = c"uv_timer_stop": fn(*mut UvHandle) -> c_int;
    close = c"uv_close": fn(*mut UvHandle, Option<UvCallback>);
    uv_ref = c"uv_ref": fn(*mut UvHandle);
    uv_unref = c"uv_unref": fn(*mut UvHandle);
    #[cfg(target_os = "macos")]
    backend_fd = c"uv_backend_fd": fn(*const UvLoop) -> c_int;
    #[cfg(target_os = "macos")]
    backend_timeout = c"uv_backend_timeout": fn(*const UvLoop) -> c_int;
  }

  impl Uv {
    pub(super) fn get() -> Option<&'static Uv> {
      static UV: OnceLock<Option<Uv>> = OnceLock::new();
      UV.get_or_init(resolve_uv).as_ref()
    }

    fn handle_layout(&self, handle_type: c_int) -> Layout {
      // SAFETY: Both values are valid handle types.
      let size = unsafe { (self.handle_size)(handle_type) };
      // libuv handles are plain C structs; 16 bytes covers their strictest member alignment.
      Layout::from_size_align(size, 16).expect("libuv handle size fits in a Layout")
    }
  }

  /// State shared by the JavaScript object, its libuv handles and the environment cleanup hook.
  /// Each of them holds a strong reference, so it outlives whichever is released last.
  pub(super) struct Integration {
    env: sys::napi_env,
    uv: &'static Uv,
    #[cfg(target_os = "macos")]
    uv_loop: *mut UvLoop,
    pump: *mut UvHandle,
    #[cfg(target_os = "macos")]
    idle: Cell<*mut UvHandle>,
    callback: Cell<sys::napi_ref>,
    async_context: Cell<sys::napi_async_context>,
    #[cfg(target_os = "macos")]
    wake_source: RefCell<Option<WakeSource>>,
    cleanup_hook_data: Cell<*const Integration>,
    closed: Cell<bool>,
  }

  impl Integration {
    pub(super) fn start(
      env: Env,
      on_prepare: Function<f64, ()>,
      keep_alive: bool,
    ) -> Result<Rc<Self>> {
      let uv = Uv::get().ok_or_else(|| {
        Error::new(
          Status::GenericFailure,
          "The host process does not export the libuv functions WebviewJS needs",
        )
      })?;
      let raw_env = env.raw();

      let mut uv_loop = ptr::null_mut();
      check_status!(
        unsafe { sys::napi_get_uv_event_loop(raw_env, &mut uv_loop) },
        "Failed to get the libuv event loop"
      )?;
      if uv_loop.is_null() {
        return Err(Error::new(
          Status::GenericFailure,
          "The host returned a null libuv event loop",
        ));
      }
      #[cfg(target_os = "macos")]
      let wake_source = {
        // SAFETY: The loop belongs to this environment and outlives it.
        let fd = unsafe { (uv.backend_fd)(uv_loop) };
        if fd < 0 {
          return Err(Error::new(
            Status::GenericFailure,
            "The libuv event loop has no pollable backend file descriptor",
          ));
        }
        WakeSource::new(fd)?
      };

      let resource_name = env.create_string("WebviewEventLoop")?;
      let mut callback = ptr::null_mut();
      check_status!(
        unsafe { sys::napi_create_reference(raw_env, on_prepare.value().value, 1, &mut callback) },
        "Failed to reference the event loop callback"
      )?;

      let mut async_context = ptr::null_mut();
      let status = unsafe {
        sys::napi_async_init(
          raw_env,
          ptr::null_mut(),
          resource_name.value().value,
          &mut async_context,
        )
      };
      if status != sys::Status::napi_ok {
        unsafe { sys::napi_delete_reference(raw_env, callback) };
        return Err(Error::new(
          Status::from(status),
          "Failed to create the event loop async context",
        ));
      }

      let pump_layout = uv.handle_layout(PUMP_HANDLE_TYPE);
      let pump = allocate_handle(pump_layout);
      // SAFETY: The handle is a correctly sized and aligned allocation for this loop.
      let status = unsafe { (uv.pump_init)(uv_loop, pump) };
      if status != 0 {
        unsafe {
          alloc::dealloc(pump.cast(), pump_layout);
          sys::napi_delete_reference(raw_env, callback);
          sys::napi_async_destroy(raw_env, async_context);
        }
        return Err(uv_error("initialize pump handle", status));
      }

      let integration = Rc::new(Integration {
        env: raw_env,
        uv,
        #[cfg(target_os = "macos")]
        uv_loop,
        pump,
        #[cfg(target_os = "macos")]
        idle: Cell::new(ptr::null_mut()),
        callback: Cell::new(callback),
        async_context: Cell::new(async_context),
        #[cfg(target_os = "macos")]
        wake_source: RefCell::new(Some(wake_source)),
        cleanup_hook_data: Cell::new(ptr::null()),
        closed: Cell::new(false),
      });

      // SAFETY: The initialised handle retains the integration until its close callback.
      unsafe {
        (uv.handle_set_data)(pump, Rc::into_raw(Rc::clone(&integration)) as *mut c_void);
      }

      #[cfg(target_os = "macos")]
      {
        let idle_layout = uv.handle_layout(UV_IDLE);
        let idle = allocate_handle(idle_layout);
        let status = unsafe { (uv.idle_init)(uv_loop, idle) };
        if status != 0 {
          unsafe { alloc::dealloc(idle.cast(), idle_layout) };
          integration.close();
          return Err(uv_error("initialize idle handle", status));
        }
        integration.idle.set(idle);
        unsafe {
          (uv.handle_set_data)(idle, Rc::into_raw(Rc::clone(&integration)) as *mut c_void);
          (uv.uv_unref)(idle);
        }
      }

      #[cfg(target_os = "macos")]
      let status = unsafe { (uv.prepare_start)(pump, on_pump_callback) };
      #[cfg(not(target_os = "macos"))]
      let status = unsafe { (uv.timer_start)(pump, on_pump_callback, 0, POLL_INTERVAL_MS) };
      if status != 0 {
        integration.close();
        return Err(uv_error("start pump handle", status));
      }
      integration.set_keep_alive(keep_alive);

      let hook_data = Rc::into_raw(Rc::clone(&integration));
      let status = unsafe {
        sys::napi_add_env_cleanup_hook(raw_env, Some(on_env_cleanup), hook_data as *mut c_void)
      };
      if status == sys::Status::napi_ok {
        integration.cleanup_hook_data.set(hook_data);
      } else {
        // SAFETY: The hook was not registered, so this is the only owner of `hook_data`.
        drop(unsafe { Rc::from_raw(hook_data) });
        integration.close();
        return Err(Error::new(
          Status::from(status),
          "Failed to register the event loop cleanup hook",
        ));
      }

      Ok(integration)
    }

    pub(super) fn set_keep_alive(&self, keep_alive: bool) {
      if self.closed.get() {
        return;
      }
      // SAFETY: The pump handle is initialised and not closing.
      unsafe {
        if keep_alive {
          (self.uv.uv_ref)(self.pump);
        } else {
          (self.uv.uv_unref)(self.pump);
        }
      }
    }

    pub(super) fn close(&self) {
      self.close_handles();

      let hook_data = self.cleanup_hook_data.replace(ptr::null());
      if !hook_data.is_null() {
        // SAFETY: The hook was registered with exactly this function and argument, and removing
        // it transfers ownership of its reference back to us.
        unsafe {
          sys::napi_remove_env_cleanup_hook(self.env, Some(on_env_cleanup), hook_data as *mut _);
          drop(Rc::from_raw(hook_data));
        }
      }

      let callback = self.callback.replace(ptr::null_mut());
      if !callback.is_null() {
        unsafe { sys::napi_delete_reference(self.env, callback) };
      }
      let async_context = self.async_context.replace(ptr::null_mut());
      if !async_context.is_null() {
        unsafe { sys::napi_async_destroy(self.env, async_context) };
      }
    }

    /// Stops the handles and the wake source without calling back into the JavaScript engine,
    /// which may already be tearing down.
    fn close_handles(&self) {
      if self.closed.replace(true) {
        return;
      }
      #[cfg(target_os = "macos")]
      self.wake_source.borrow_mut().take();
      // SAFETY: The handles are initialised and closed only here. Their close callbacks free
      // them and release the references stored in their data fields.
      unsafe {
        (self.uv.pump_stop)(self.pump);
        (self.uv.close)(self.pump, Some(on_pump_closed));
        #[cfg(target_os = "macos")]
        if !self.idle.get().is_null() {
          (self.uv.idle_stop)(self.idle.get());
          (self.uv.close)(self.idle.get(), Some(on_idle_closed));
        }
      }
    }

    fn on_pump(&self) {
      if self.closed.get() {
        return;
      }

      #[cfg(target_os = "macos")]
      {
        // SAFETY: The handles are initialised and not closing.
        let timeout = unsafe {
          // The idle handle would make the backend timeout zero, so stop it before reading it.
          (self.uv.idle_stop)(self.idle.get());
          (self.uv.backend_timeout)(self.uv_loop)
        };
        if let Some(wake_source) = self.wake_source.borrow().as_ref() {
          wake_source.arm();
        }

        self.call_javascript(timeout);

        // The callback may have closed the integration.
        if !self.closed.get() {
          unsafe { (self.uv.idle_start)(self.idle.get(), on_idle_callback) };
        }
      }
      #[cfg(not(target_os = "macos"))]
      self.call_javascript(0);
    }

    fn call_javascript(&self, timeout: c_int) {
      let env = self.env;
      let timeout_ms = if timeout < 0 {
        f64::INFINITY
      } else {
        f64::from(timeout)
      };

      // SAFETY: libuv calls handles on the environment's thread with no JavaScript on the stack,
      // so opening a handle scope and making a top-level callback is valid here.
      unsafe {
        let mut scope = ptr::null_mut();
        if sys::napi_open_handle_scope(env, &mut scope) != sys::Status::napi_ok {
          return;
        }

        let mut function = ptr::null_mut();
        let mut receiver = ptr::null_mut();
        let mut argument = ptr::null_mut();
        let mut result = ptr::null_mut();
        let ready = sys::napi_get_reference_value(env, self.callback.get(), &mut function)
          == sys::Status::napi_ok
          && !function.is_null()
          // napi_make_callback converts its receiver to an object, so it cannot be undefined.
          && sys::napi_get_global(env, &mut receiver) == sys::Status::napi_ok
          && sys::napi_create_double(env, timeout_ms, &mut argument) == sys::Status::napi_ok;

        if ready {
          let status = sys::napi_make_callback(
            env,
            self.async_context.get(),
            receiver,
            function,
            1,
            &argument,
            &mut result,
          );
          if status == sys::Status::napi_pending_exception {
            // Report the exception the way Node reports one thrown from a timer callback.
            let mut exception = ptr::null_mut();
            sys::napi_get_and_clear_last_exception(env, &mut exception);
            sys::napi_fatal_exception(env, exception);
          }
        }

        sys::napi_close_handle_scope(env, scope);
      }
    }
  }

  fn uv_error(operation: &str, status: c_int) -> Error {
    Error::new(
      Status::GenericFailure,
      format!("Failed to {operation}: libuv returned {status}"),
    )
  }

  fn allocate_handle(layout: Layout) -> *mut UvHandle {
    // SAFETY: libuv handle layouts are never zero-sized.
    let handle = unsafe { alloc::alloc_zeroed(layout) };
    if handle.is_null() {
      alloc::handle_alloc_error(layout);
    }
    handle.cast()
  }

  /// Takes back the integration reference stored on a handle by `start`.
  unsafe fn take_handle_reference(uv: &Uv, handle: *mut UvHandle) -> Rc<Integration> {
    Rc::from_raw((uv.handle_get_data)(handle) as *const Integration)
  }

  unsafe extern "C" fn on_pump_callback(handle: *mut UvHandle) {
    let Some(uv) = Uv::get() else {
      return;
    };
    // SAFETY: The data field holds a reference that lives until the handle's close callback.
    let integration = &*((uv.handle_get_data)(handle) as *const Integration);
    integration.on_pump();
  }

  #[cfg(target_os = "macos")]
  unsafe extern "C" fn on_idle_callback(_handle: *mut UvHandle) {}

  unsafe extern "C" fn on_pump_closed(handle: *mut UvHandle) {
    if let Some(uv) = Uv::get() {
      drop(take_handle_reference(uv, handle));
      alloc::dealloc(handle.cast(), uv.handle_layout(PUMP_HANDLE_TYPE));
    }
  }

  #[cfg(target_os = "macos")]
  unsafe extern "C" fn on_idle_closed(handle: *mut UvHandle) {
    if let Some(uv) = Uv::get() {
      drop(take_handle_reference(uv, handle));
      alloc::dealloc(handle.cast(), uv.handle_layout(UV_IDLE));
    }
  }

  unsafe extern "C" fn on_env_cleanup(data: *mut c_void) {
    // SAFETY: Node passes back the reference registered in `start` exactly once.
    let integration = Rc::from_raw(data as *const Integration);
    integration.cleanup_hook_data.set(ptr::null());
    integration.close_handles();
  }

  #[cfg(target_os = "macos")]
  use macos::WakeSource;

  #[cfg(target_os = "macos")]
  mod macos {
    use super::*;
    /// Wakes the main run loop when libuv's backend file descriptor becomes readable.
    ///
    /// libuv's kqueue descriptor is readable while it has pending events. `CFFileDescriptor`
    /// watches it from Core Foundation's own manager thread and signals a run loop source on the
    /// main thread, whose callout ends a waiting pump.
    pub(super) struct WakeSource {
      descriptor: CFFileDescriptorRef,
      source: CFRunLoopSourceRef,
    }

    impl WakeSource {
      pub(super) fn new(fd: c_int) -> Result<Self> {
        // SAFETY: The callback ignores its arguments, and no context is needed.
        unsafe {
          let descriptor =
            CFFileDescriptorCreate(ptr::null(), fd, false, on_backend_readable, ptr::null());
          if descriptor.is_null() {
            return Err(Error::new(
              Status::GenericFailure,
              "Failed to watch the libuv backend file descriptor",
            ));
          }
          let source = CFFileDescriptorCreateRunLoopSource(ptr::null(), descriptor, 0);
          if source.is_null() {
            CFFileDescriptorInvalidate(descriptor);
            CFRelease(descriptor.cast());
            return Err(Error::new(
              Status::GenericFailure,
              "Failed to create a run loop source for the libuv backend",
            ));
          }
          // The default mode only: inside a modal or tracking loop the pump cannot return to
          // libuv anyway, so waking it there would only repeat work.
          CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopDefaultMode);
          Ok(Self { descriptor, source })
        }
      }

      /// Requests one notification. Core Foundation disables the callback after it fires.
      pub(super) fn arm(&self) {
        super::super::BACKEND_READY.with(|ready| ready.set(false));
        // SAFETY: The descriptor is valid until `drop`.
        unsafe {
          CFFileDescriptorEnableCallBacks(self.descriptor, K_CF_FILE_DESCRIPTOR_READ_CALLBACK)
        };
      }
    }

    impl Drop for WakeSource {
      fn drop(&mut self) {
        // SAFETY: Both objects were created in `new` and are released only here. The descriptor
        // does not own libuv's file descriptor.
        unsafe {
          CFRunLoopSourceInvalidate(self.source);
          CFRelease(self.source.cast());
          CFFileDescriptorInvalidate(self.descriptor);
          CFRelease(self.descriptor.cast());
        }
      }
    }

    extern "C" fn on_backend_readable(
      _descriptor: CFFileDescriptorRef,
      _callback_types: CFOptionFlags,
      _info: *mut c_void,
    ) {
      // libuv reads the events itself. The flag makes the pump return at its next idle point,
      // whether this callout woke the run loop or ran before it went to sleep.
      super::super::BACKEND_READY.with(|ready| ready.set(true));
    }

    type CFFileDescriptorRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFStringRef = *const c_void;
    type CFOptionFlags = std::ffi::c_ulong;
    type CFIndex = std::ffi::c_long;
    type CFFileDescriptorCallBack = extern "C" fn(CFFileDescriptorRef, CFOptionFlags, *mut c_void);

    const K_CF_FILE_DESCRIPTOR_READ_CALLBACK: CFOptionFlags = 1;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
      static kCFRunLoopDefaultMode: CFStringRef;

      fn CFFileDescriptorCreate(
        allocator: *const c_void,
        fd: c_int,
        close_on_invalidate: bool,
        callout: CFFileDescriptorCallBack,
        context: *const c_void,
      ) -> CFFileDescriptorRef;
      fn CFFileDescriptorEnableCallBacks(descriptor: CFFileDescriptorRef, types: CFOptionFlags);
      fn CFFileDescriptorCreateRunLoopSource(
        allocator: *const c_void,
        descriptor: CFFileDescriptorRef,
        order: CFIndex,
      ) -> CFRunLoopSourceRef;
      fn CFFileDescriptorInvalidate(descriptor: CFFileDescriptorRef);
      fn CFRunLoopGetMain() -> CFRunLoopRef;
      fn CFRunLoopAddSource(run_loop: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
      fn CFRunLoopSourceInvalidate(source: CFRunLoopSourceRef);
      fn CFRelease(object: *const c_void);
    }
  }
}
