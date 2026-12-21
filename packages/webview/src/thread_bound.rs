use std::{
  mem::ManuallyDrop,
  thread::{self, ThreadId},
};

/// Holds a value that may only be used on the thread that created it.
///
/// Wry requires `Send + Sync` custom protocol handlers because its Android
/// backend may call them from another thread. The desktop backends call them on
/// the thread that built the webview, which is the Node.js thread that owns the
/// JavaScript references the handlers use. Access is checked at runtime, and a
/// value dropped on another thread is leaked instead of dropped there.
pub(crate) struct ThreadBound<T> {
  value: ManuallyDrop<T>,
  owner: ThreadId,
}

// SAFETY: the value is only reachable through `get`, which returns it only on
// the owner thread, and `Drop` only drops it on the owner thread.
unsafe impl<T> Send for ThreadBound<T> {}
unsafe impl<T> Sync for ThreadBound<T> {}

impl<T> ThreadBound<T> {
  pub(crate) fn new(value: T) -> Self {
    Self {
      value: ManuallyDrop::new(value),
      owner: thread::current().id(),
    }
  }

  /// Returns the value, or `None` when called from another thread.
  pub(crate) fn get(&self) -> Option<&T> {
    if self.is_owner_thread() {
      Some(&self.value)
    } else {
      None
    }
  }

  fn is_owner_thread(&self) -> bool {
    thread::current().id() == self.owner
  }
}

impl<T> Drop for ThreadBound<T> {
  fn drop(&mut self) {
    if self.is_owner_thread() {
      // SAFETY: the value is dropped once, here, and never used afterwards.
      unsafe { ManuallyDrop::drop(&mut self.value) };
    }
  }
}

#[cfg(test)]
mod tests {
  use super::ThreadBound;
  use std::{
    rc::Rc,
    sync::{
      atomic::{AtomicBool, Ordering},
      Arc,
    },
    thread,
  };

  struct DropFlag(Arc<AtomicBool>);

  impl Drop for DropFlag {
    fn drop(&mut self) {
      self.0.store(true, Ordering::SeqCst);
    }
  }

  #[test]
  fn returns_the_value_on_the_owner_thread() {
    let bound = ThreadBound::new(Rc::new(7));

    let value = bound.get().map(|value| **value);

    assert_eq!(value, Some(7));
  }

  #[test]
  fn hides_the_value_from_other_threads() {
    let bound = Arc::new(ThreadBound::new(Rc::new(7)));
    let shared = Arc::clone(&bound);

    let visible = thread::spawn(move || shared.get().is_some())
      .join()
      .unwrap();

    assert!(!visible);
  }

  #[test]
  fn drops_the_value_on_the_owner_thread() {
    let dropped = Arc::new(AtomicBool::new(false));
    let bound = ThreadBound::new(DropFlag(Arc::clone(&dropped)));

    drop(bound);

    assert!(dropped.load(Ordering::SeqCst));
  }

  #[test]
  fn leaks_the_value_when_dropped_on_another_thread() {
    let dropped = Arc::new(AtomicBool::new(false));
    let bound = ThreadBound::new(DropFlag(Arc::clone(&dropped)));

    thread::spawn(move || drop(bound)).join().unwrap();

    assert!(!dropped.load(Ordering::SeqCst));
  }
}
