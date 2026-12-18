// Copyright 2014-2021 The winit contributors
// Copyright 2021-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0

use std::{
  cell::{RefCell, RefMut},
  collections::VecDeque,
  fmt::{self, Debug},
  hint::unreachable_unchecked,
  mem,
  rc::{Rc, Weak},
  sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, MutexGuard,
  },
  time::{Duration, Instant},
};

use objc2_app_kit::{NSApp, NSApplication, NSApplicationActivationPolicy, NSWindow};
use objc2_foundation::{MainThreadMarker, NSAutoreleasePool, NSSize};
use std::sync::LazyLock;

use crate::{
  dpi::LogicalSize,
  event::{Event, StartCause, WindowEvent},
  event_loop::{ControlFlow, EventLoopWindowTarget as RootWindowTarget},
  platform::macos::ActivationPolicy,
  platform_impl::{
    get_aux_state_mut,
    platform::{
      app_delegate::AppDelegate,
      event::{EventProxy, EventWrapper},
      event_loop::{post_dummy_event, PanicInfo},
      observer::{CFRunLoopGetMain, CFRunLoopWakeUp, EventLoopWaker},
      util::{self, Never},
      window::get_window_id,
    },
  },
  window::WindowId,
};

use super::set_dock_visibility;

static HANDLER: LazyLock<Handler> = LazyLock::new(|| Default::default());

impl<'a, Never> Event<'a, Never> {
  fn userify<T: 'static>(self) -> Event<'a, T> {
    self
      .map_nonuser_event()
      // `Never` can't be constructed, so the `UserEvent` variant can't
      // be present here.
      .unwrap_or_else(|_| unsafe { unreachable_unchecked() })
  }
}

pub trait EventHandler: Debug {
  // Not sure probably it should accept Event<'static, Never>
  fn handle_nonuser_event(&mut self, event: Event<'_, Never>, control_flow: &mut ControlFlow);
  fn handle_user_events(&mut self, control_flow: &mut ControlFlow);
}

struct EventLoopHandler<T: 'static> {
  callback: Weak<RefCell<dyn FnMut(Event<'_, T>, &RootWindowTarget<T>, &mut ControlFlow)>>,
  window_target: Rc<RootWindowTarget<T>>,
}

impl<T> EventLoopHandler<T> {
  fn with_callback<F>(&mut self, f: F)
  where
    F: FnOnce(
      &mut EventLoopHandler<T>,
      RefMut<'_, dyn FnMut(Event<'_, T>, &RootWindowTarget<T>, &mut ControlFlow)>,
    ),
  {
    if let Some(callback) = self.callback.upgrade() {
      let callback = callback.borrow_mut();
      (f)(self, callback);
    } else {
      panic!(
        "Tried to dispatch an event, but the event loop that \
                owned the event handler callback seems to be destroyed"
      );
    }
  }
}

impl<T> Debug for EventLoopHandler<T> {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter
      .debug_struct("EventLoopHandler")
      .field("window_target", &self.window_target)
      .finish()
  }
}

impl<T> EventHandler for EventLoopHandler<T> {
  fn handle_nonuser_event(&mut self, event: Event<'_, Never>, control_flow: &mut ControlFlow) {
    self.with_callback(|this, mut callback| {
      if let ControlFlow::ExitWithCode(code) = *control_flow {
        let dummy = &mut ControlFlow::ExitWithCode(code);
        (callback)(event.userify(), &this.window_target, dummy);
      } else {
        (callback)(event.userify(), &this.window_target, control_flow);
      }
    });
  }

  fn handle_user_events(&mut self, control_flow: &mut ControlFlow) {
    self.with_callback(|this, mut callback| {
      for event in this.window_target.p.receiver.try_iter() {
        if let ControlFlow::ExitWithCode(code) = *control_flow {
          let dummy = &mut ControlFlow::ExitWithCode(code);
          (callback)(Event::UserEvent(event), &this.window_target, dummy);
        } else {
          (callback)(Event::UserEvent(event), &this.window_target, control_flow);
        }
      }
    });
  }
}

/// How long a pump may sleep once it reaches an idle run loop boundary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum PumpWait {
  /// Not inside a waiting pump; the waker follows the control flow alone.
  #[default]
  Disabled,
  /// Sleep until the handler selects `ControlFlow::Poll`.
  Indefinite,
  /// Sleep until the handler selects `ControlFlow::Poll` or the deadline passes.
  Until(Instant),
}

/// What a waiting pump does when the run loop is about to sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PumpIdleAction {
  /// Stop the application and return from the pump.
  Return,
  /// Sleep until the given time, or until a native event without one.
  Sleep(Option<Instant>),
}

impl PumpWait {
  /// Decides whether a waiting pump returns at an idle boundary, or how long it sleeps.
  /// Returns `None` outside a waiting pump.
  fn idle_action(self, control_flow: ControlFlow, now: Instant) -> Option<PumpIdleAction> {
    let deadline = match self {
      PumpWait::Disabled => return None,
      PumpWait::Indefinite => None,
      PumpWait::Until(deadline) if now >= deadline => return Some(PumpIdleAction::Return),
      PumpWait::Until(deadline) => Some(deadline),
    };
    let action = match control_flow {
      ControlFlow::Poll | ControlFlow::ExitWithCode(_) => PumpIdleAction::Return,
      ControlFlow::Wait => PumpIdleAction::Sleep(deadline),
      ControlFlow::WaitUntil(requested) => PumpIdleAction::Sleep(Some(
        deadline.map_or(requested, |deadline| deadline.min(requested)),
      )),
    };
    Some(action)
  }
}

#[derive(Default)]
struct Handler {
  ready: AtomicBool,
  in_callback: AtomicBool,
  control_flow: Mutex<ControlFlow>,
  control_flow_prev: Mutex<ControlFlow>,
  start_time: Mutex<Option<Instant>>,
  callback: Mutex<Option<Box<dyn EventHandler>>>,
  pending_events: Mutex<VecDeque<EventWrapper>>,
  pending_redraw: Mutex<Vec<WindowId>>,
  waker: Mutex<EventLoopWaker>,
  stop_on_launch: AtomicBool,
  stop_before_wait: AtomicBool,
  stop_after_wait: AtomicBool,
  stop_on_redraw: AtomicBool,
  // A pump must pass one idle boundary so AppKit sources can run before it returns.
  skip_before_wait_once: AtomicBool,
  pump_wait: Mutex<PumpWait>,
}

unsafe impl Send for Handler {}
unsafe impl Sync for Handler {}

impl Handler {
  fn events(&self) -> MutexGuard<'_, VecDeque<EventWrapper>> {
    self.pending_events.lock().unwrap()
  }

  fn redraw<'a>(&'a self) -> MutexGuard<'a, Vec<WindowId>> {
    self.pending_redraw.lock().unwrap()
  }

  fn waker(&self) -> MutexGuard<'_, EventLoopWaker> {
    self.waker.lock().unwrap()
  }

  fn is_ready(&self) -> bool {
    self.ready.load(Ordering::Acquire)
  }

  fn has_callback(&self) -> bool {
    self.callback.lock().unwrap().is_some()
  }

  fn set_ready(&self) {
    self.ready.store(true, Ordering::Release);
  }

  /// Returns the exit code and resets the control flow, which lives in this process-wide handler
  /// and would otherwise make every later event loop exit on its first iteration.
  fn take_exit_code(&self) -> i32 {
    let mut control_flow = self.control_flow.lock().unwrap();
    let code = match *control_flow {
      ControlFlow::ExitWithCode(code) => code,
      _ => 0,
    };
    *control_flow = ControlFlow::default();
    // Report a change on the next iteration, so `cleared` arms the waker for the new flow.
    *self.control_flow_prev.lock().unwrap() = ControlFlow::Wait;
    code
  }

  fn should_exit(&self) -> bool {
    matches!(
      *self.control_flow.lock().unwrap(),
      ControlFlow::ExitWithCode(_)
    )
  }

  fn get_control_flow_and_update_prev(&self) -> ControlFlow {
    let control_flow = self.control_flow.lock().unwrap();
    *self.control_flow_prev.lock().unwrap() = *control_flow;
    *control_flow
  }

  fn get_old_and_new_control_flow(&self) -> (ControlFlow, ControlFlow) {
    let old = *self.control_flow_prev.lock().unwrap();
    let new = *self.control_flow.lock().unwrap();
    (old, new)
  }

  fn get_start_time(&self) -> Option<Instant> {
    *self.start_time.lock().unwrap()
  }

  fn update_start_time(&self) {
    *self.start_time.lock().unwrap() = Some(Instant::now());
  }

  fn take_events(&self) -> VecDeque<EventWrapper> {
    mem::take(&mut *self.events())
  }

  fn should_redraw(&self) -> Vec<WindowId> {
    mem::take(&mut *self.redraw())
  }

  fn get_in_callback(&self) -> bool {
    self.in_callback.load(Ordering::Acquire)
  }

  fn set_in_callback(&self, in_callback: bool) {
    self.in_callback.store(in_callback, Ordering::Release);
  }

  fn handle_nonuser_event(&self, wrapper: EventWrapper) {
    if let Some(ref mut callback) = *self.callback.lock().unwrap() {
      match wrapper {
        EventWrapper::StaticEvent(event) => {
          callback.handle_nonuser_event(event, &mut self.control_flow.lock().unwrap())
        }
        EventWrapper::EventProxy(proxy) => self.handle_proxy(proxy, callback),
      }
    }
  }

  fn handle_user_events(&self) {
    if let Some(ref mut callback) = *self.callback.lock().unwrap() {
      callback.handle_user_events(&mut self.control_flow.lock().unwrap());
    }
  }

  fn handle_scale_factor_changed_event(
    &self,
    callback: &mut Box<dyn EventHandler + 'static>,
    ns_window: &NSWindow,
    suggested_size: LogicalSize<f64>,
    scale_factor: f64,
  ) {
    let mut size = suggested_size.to_physical(scale_factor);
    let old_size = size;
    let event = Event::WindowEvent {
      window_id: WindowId(get_window_id(ns_window)),
      event: WindowEvent::ScaleFactorChanged {
        scale_factor,
        new_inner_size: &mut size,
      },
    };

    callback.handle_nonuser_event(event, &mut self.control_flow.lock().unwrap());

    if old_size != size {
      let logical_size = size.to_logical(scale_factor);
      let size = NSSize::new(logical_size.width, logical_size.height);
      NSWindow::setContentSize(ns_window, size);
    }
  }

  fn handle_proxy(&self, proxy: EventProxy, callback: &mut Box<dyn EventHandler + 'static>) {
    match proxy {
      EventProxy::DpiChangedProxy {
        ns_window,
        suggested_size,
        scale_factor,
      } => {
        self.handle_scale_factor_changed_event(callback, &ns_window, suggested_size, scale_factor)
      }
    }
  }

  fn prepare_pump(&self, timeout: Option<Duration>) {
    self.stop_on_launch.store(false, Ordering::Release);
    self.stop_before_wait.store(false, Ordering::Release);
    self.stop_after_wait.store(false, Ordering::Release);
    self.stop_on_redraw.store(false, Ordering::Release);

    if !self.is_ready() {
      self.stop_on_launch.store(true, Ordering::Release);
      return;
    }

    match timeout {
      Some(timeout) if timeout.is_zero() => {
        self.stop_before_wait.store(true, Ordering::Release);
        self.skip_before_wait_once.store(true, Ordering::Release);
        self.stop_on_redraw.store(true, Ordering::Release);
      }
      _ => {
        // Keep dispatching and sleeping until `cleared` sees the handler ask for Poll or the
        // deadline pass. Native activity that the handler ignores does not end the pump.
        let deadline = timeout.and_then(|timeout| Instant::now().checked_add(timeout));
        *self.pump_wait.lock().unwrap() = match deadline {
          Some(deadline) => PumpWait::Until(deadline),
          None => PumpWait::Indefinite,
        };
      }
    }
  }

  fn clear_pump_state(&self) {
    self.stop_on_launch.store(false, Ordering::Release);
    self.stop_before_wait.store(false, Ordering::Release);
    self.stop_after_wait.store(false, Ordering::Release);
    self.stop_on_redraw.store(false, Ordering::Release);
    self.skip_before_wait_once.store(false, Ordering::Release);

    let mut pump_wait = self.pump_wait.lock().unwrap();
    if *pump_wait != PumpWait::Disabled {
      *pump_wait = PumpWait::Disabled;
      // A waiting pump arms the waker without the change tracking in `cleared`. Leave the waker
      // stopped and the previous flow at Wait, so a later run re-arms it for any other flow.
      self.waker().stop();
      *self.control_flow_prev.lock().unwrap() = ControlFlow::Wait;
    }
  }

  fn pump_wait(&self) -> PumpWait {
    *self.pump_wait.lock().unwrap()
  }

  fn take_stop_on_launch(&self) -> bool {
    self.stop_on_launch.swap(false, Ordering::AcqRel)
  }

  fn take_stop_before_wait(&self) -> bool {
    self.stop_before_wait.swap(false, Ordering::AcqRel)
  }

  fn take_stop_after_wait(&self) -> bool {
    self.stop_after_wait.swap(false, Ordering::AcqRel)
  }

  fn take_stop_on_redraw(&self) -> bool {
    self.stop_on_redraw.swap(false, Ordering::AcqRel)
  }
}

pub enum AppState {}

impl AppState {
  pub fn set_callback<T>(
    callback: Weak<RefCell<dyn FnMut(Event<'_, T>, &RootWindowTarget<T>, &mut ControlFlow)>>,
    window_target: Rc<RootWindowTarget<T>>,
  ) {
    *HANDLER.callback.lock().unwrap() = Some(Box::new(EventLoopHandler {
      callback,
      window_target,
    }));
  }

  pub fn prepare_pump(timeout: Option<Duration>) {
    HANDLER.prepare_pump(timeout);
  }

  pub fn clear_pump_state() {
    HANDLER.clear_pump_state();
  }

  pub fn is_launched() -> bool {
    HANDLER.is_ready()
  }

  pub fn should_exit() -> bool {
    HANDLER.should_exit()
  }

  pub fn clear_callback() {
    HANDLER.callback.lock().unwrap().take();
  }

  pub fn exit() -> i32 {
    HANDLER.set_in_callback(true);
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::LoopDestroyed));
    HANDLER.set_in_callback(false);
    HANDLER.callback.lock().unwrap().take();
    HANDLER.waker().stop();
    HANDLER.take_exit_code()
  }

  pub fn launched(app_delegate: &AppDelegate) {
    apply_activation_policy(app_delegate);

    unsafe {
      let mtm = MainThreadMarker::new().unwrap();
      let ns_app = NSApp(mtm);
      window_activation_hack(&ns_app);
      let ignore = get_aux_state_mut(app_delegate).activate_ignoring_other_apps;
      #[allow(deprecated)]
      ns_app.activateIgnoringOtherApps(ignore);

      let dock_visible = get_aux_state_mut(app_delegate).dock_visibility;
      if !dock_visible {
        set_dock_visibility(app_delegate, dock_visible);
      }
    };
    HANDLER.set_ready();
    HANDLER.waker().start();
    HANDLER.set_in_callback(true);
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::NewEvents(
      StartCause::Init,
    )));
    HANDLER.set_in_callback(false);

    if HANDLER.take_stop_on_launch() {
      stop_app_immediately();
    }
  }

  pub fn open_urls(urls: Vec<url::Url>) {
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::Opened { urls }));
  }

  pub fn reopen(has_visible_windows: bool) {
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::Reopen {
      has_visible_windows,
    }));
  }

  pub fn wakeup(panic_info: Weak<PanicInfo>) {
    let panic_info = panic_info
      .upgrade()
      .expect("The panic info must exist here. This failure indicates a developer error.");
    // Return when in callback due to https://github.com/rust-windowing/winit/issues/1779
    if panic_info.is_panicking()
      || !HANDLER.is_ready()
      || !HANDLER.has_callback()
      || HANDLER.get_in_callback()
    {
      return;
    }

    if HANDLER.take_stop_after_wait() {
      stop_app_immediately();
      return;
    }

    let start = HANDLER.get_start_time().unwrap();
    let cause = match HANDLER.get_control_flow_and_update_prev() {
      ControlFlow::Poll => StartCause::Poll,
      ControlFlow::Wait => StartCause::WaitCancelled {
        start,
        requested_resume: None,
      },
      ControlFlow::WaitUntil(requested_resume) => {
        if Instant::now() >= requested_resume {
          StartCause::ResumeTimeReached {
            start,
            requested_resume,
          }
        } else {
          StartCause::WaitCancelled {
            start,
            requested_resume: Some(requested_resume),
          }
        }
      }
      ControlFlow::ExitWithCode(_) => StartCause::Poll, //panic!("unexpected `ControlFlow::Exit`"),
    };
    HANDLER.set_in_callback(true);
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::NewEvents(cause)));
    HANDLER.set_in_callback(false);
  }

  // This is called from multiple threads at present
  pub fn queue_redraw(window_id: WindowId) {
    let mut pending_redraw = HANDLER.redraw();
    if !pending_redraw.contains(&window_id) {
      pending_redraw.push(window_id);
    }
    unsafe {
      let rl = CFRunLoopGetMain();
      CFRunLoopWakeUp(rl);
    }
  }

  pub fn handle_redraw(window_id: WindowId) {
    // AppKit can call `drawRect:` synchronously while the event handler is already running on
    // the main thread, for example when a sheet attaches to the window. Re-entering the handler
    // there would lock its mutex a second time on the same thread, so queue the redraw instead.
    // Note that winit drops the redraw instead.
    if HANDLER.in_callback.swap(true, Ordering::AcqRel) {
      AppState::queue_redraw(window_id);
      return;
    }
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::RedrawRequested(window_id)));
    HANDLER.set_in_callback(false);

    if !HANDLER.skip_before_wait_once.load(Ordering::Acquire) && HANDLER.take_stop_on_redraw() {
      stop_app_immediately();
    }
  }

  pub fn queue_event(wrapper: EventWrapper) {
    if !util::is_main_thread() {
      panic!("Event queued from different thread: {:#?}", wrapper);
    }
    HANDLER.events().push_back(wrapper);
  }

  pub fn queue_events(mut wrappers: VecDeque<EventWrapper>) {
    if !util::is_main_thread() {
      panic!("Events queued from different thread: {:#?}", wrappers);
    }
    HANDLER.events().append(&mut wrappers);
  }

  pub fn cleared(panic_info: Weak<PanicInfo>) {
    let panic_info = panic_info
      .upgrade()
      .expect("The panic info must exist here. This failure indicates a developer error.");
    // Return when in callback due to https://github.com/rust-windowing/winit/issues/1779
    if panic_info.is_panicking()
      || !HANDLER.is_ready()
      || !HANDLER.has_callback()
      || HANDLER.get_in_callback()
    {
      return;
    }
    HANDLER.set_in_callback(true);
    HANDLER.handle_user_events();
    for event in HANDLER.take_events() {
      HANDLER.handle_nonuser_event(event);
    }
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::MainEventsCleared));
    for window_id in HANDLER.should_redraw() {
      HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::RedrawRequested(window_id)));
    }
    HANDLER.handle_nonuser_event(EventWrapper::StaticEvent(Event::RedrawEventsCleared));
    HANDLER.set_in_callback(false);
    let should_exit = HANDLER.should_exit();
    let should_stop_before_wait = if HANDLER.skip_before_wait_once.swap(false, Ordering::AcqRel) {
      // Avoid sleeping even when the callback selected ControlFlow::Wait.
      unsafe { CFRunLoopWakeUp(CFRunLoopGetMain()) };
      false
    } else {
      HANDLER.take_stop_before_wait()
    };

    let pump_action = HANDLER
      .pump_wait()
      .idle_action(HANDLER.get_old_and_new_control_flow().1, Instant::now());

    if should_exit || should_stop_before_wait || pump_action == Some(PumpIdleAction::Return) {
      stop_app_immediately();
    }
    HANDLER.update_start_time();
    match pump_action {
      Some(PumpIdleAction::Return) => return,
      Some(PumpIdleAction::Sleep(Some(deadline))) => {
        HANDLER.waker().start_at(deadline);
        return;
      }
      Some(PumpIdleAction::Sleep(None)) => {
        HANDLER.waker().stop();
        return;
      }
      None => (),
    }
    match HANDLER.get_old_and_new_control_flow() {
      (ControlFlow::ExitWithCode(_), _) | (_, ControlFlow::ExitWithCode(_)) => (),
      (old, new) if old == new => (),
      (_, ControlFlow::Wait) => HANDLER.waker().stop(),
      (_, ControlFlow::WaitUntil(instant)) => HANDLER.waker().start_at(instant),
      (_, ControlFlow::Poll) => HANDLER.waker().start(),
    }
  }
}

/// A hack to make activation of multiple windows work when creating them before
/// `applicationDidFinishLaunching:` / `Event::Event::NewEvents(StartCause::Init)`.
///
/// Alternative to this would be the user calling `window.set_visible(true)` in
/// `StartCause::Init`.
///
/// If this becomes too bothersome to maintain, it can probably be removed
/// without too much damage.
unsafe fn window_activation_hack(ns_app: &NSApplication) {
  // Get the application's windows
  // TODO: Proper ordering of the windows
  let ns_windows = ns_app.windows();
  for ns_window in ns_windows {
    // And call `makeKeyAndOrderFront` if it was called on the window in `UnownedWindow::new`
    // This way we preserve the user's desired initial visiblity status
    // TODO: Also filter on the type/"level" of the window, and maybe other things?
    if ns_window.isVisible() {
      trace!("Activating visible window");
      ns_window.makeKeyAndOrderFront(None);
    } else {
      trace!("Skipping activating invisible window");
    }
  }
}
fn stop_app_immediately() {
  unsafe {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApp(mtm);
    let _pool = NSAutoreleasePool::new();

    app.stop(None);

    // NSApplication::stop does not take effect immediately unless another
    // event wakes the application event loop.
    post_dummy_event(&app);
  }
}

fn apply_activation_policy(app_delegate: &AppDelegate) {
  unsafe {
    let mtm = MainThreadMarker::new().unwrap();
    let ns_app = NSApp(mtm);
    // We need to delay setting the activation policy and activating the app
    // until `applicationDidFinishLaunching` has been called. Otherwise the
    // menu bar won't be interactable.
    let act_pol = get_aux_state_mut(app_delegate).activation_policy;
    ns_app.setActivationPolicy(match act_pol {
      ActivationPolicy::Regular => NSApplicationActivationPolicy::Regular,
      ActivationPolicy::Accessory => NSApplicationActivationPolicy::Accessory,
      ActivationPolicy::Prohibited => NSApplicationActivationPolicy::Prohibited,
    });
  }
}

#[cfg(test)]
mod tests {
  use super::{ControlFlow, Handler, PumpIdleAction, PumpWait};
  use std::time::{Duration, Instant};

  #[test]
  fn taking_the_exit_code_lets_a_later_event_loop_run() {
    let handler = Handler::default();
    *handler.control_flow.lock().unwrap() = ControlFlow::ExitWithCode(3);

    assert_eq!(handler.take_exit_code(), 3);
    assert!(!handler.should_exit());
    assert_eq!(
      handler.get_old_and_new_control_flow(),
      (ControlFlow::Wait, ControlFlow::Poll)
    );
    assert_eq!(handler.take_exit_code(), 0);
  }

  #[test]
  fn pumps_without_a_wait_leave_the_waker_to_the_control_flow() {
    let now = Instant::now();
    assert_eq!(PumpWait::Disabled.idle_action(ControlFlow::Wait, now), None);
    assert_eq!(PumpWait::Disabled.idle_action(ControlFlow::Poll, now), None);
  }

  #[test]
  fn waiting_pumps_return_when_the_handler_polls_or_exits() {
    let now = Instant::now();
    let later = now + Duration::from_secs(1);
    for wait in [PumpWait::Indefinite, PumpWait::Until(later)] {
      assert_eq!(
        wait.idle_action(ControlFlow::Poll, now),
        Some(PumpIdleAction::Return)
      );
      assert_eq!(
        wait.idle_action(ControlFlow::ExitWithCode(0), now),
        Some(PumpIdleAction::Return)
      );
    }
  }

  #[test]
  fn waiting_pumps_sleep_until_the_earlier_of_deadline_and_requested_time() {
    let now = Instant::now();
    let soon = now + Duration::from_millis(10);
    let later = now + Duration::from_secs(1);

    assert_eq!(
      PumpWait::Indefinite.idle_action(ControlFlow::Wait, now),
      Some(PumpIdleAction::Sleep(None))
    );
    assert_eq!(
      PumpWait::Until(later).idle_action(ControlFlow::Wait, now),
      Some(PumpIdleAction::Sleep(Some(later)))
    );
    assert_eq!(
      PumpWait::Indefinite.idle_action(ControlFlow::WaitUntil(soon), now),
      Some(PumpIdleAction::Sleep(Some(soon)))
    );
    assert_eq!(
      PumpWait::Until(later).idle_action(ControlFlow::WaitUntil(soon), now),
      Some(PumpIdleAction::Sleep(Some(soon)))
    );
    assert_eq!(
      PumpWait::Until(soon).idle_action(ControlFlow::WaitUntil(later), now),
      Some(PumpIdleAction::Sleep(Some(soon)))
    );
  }

  #[test]
  fn waiting_pumps_return_once_their_deadline_passes() {
    let now = Instant::now();
    let earlier = now - Duration::from_millis(1);
    assert_eq!(
      PumpWait::Until(earlier).idle_action(ControlFlow::Wait, now),
      Some(PumpIdleAction::Return)
    );
    assert_eq!(
      PumpWait::Until(now).idle_action(ControlFlow::Wait, now),
      Some(PumpIdleAction::Return)
    );
  }
}
