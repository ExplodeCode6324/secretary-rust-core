//! Synchronous observation in a test build only. The caller controls the
//! witness channel and waits for its independent host to interrupt the process.
use std::cell::{Cell, RefCell};

type Observer = Box<dyn Fn(&'static str)>;
thread_local! {
    static OBSERVER: RefCell<Option<Observer>> = const { RefCell::new(None) };
    static LOSE_RESPONSE: Cell<bool> = const { Cell::new(false) };
}

pub fn observe(f: impl Fn(&'static str) + 'static) {
    OBSERVER.with_borrow_mut(|observer| *observer = Some(Box::new(f)));
}

pub(crate) fn emit(stage: &'static str) {
    OBSERVER.with_borrow(|observer| {
        if let Some(f) = observer {
            f(stage)
        }
    })
}

pub fn drop_next_lookup() {
    LOSE_RESPONSE.set(true);
}

pub(crate) fn lost() -> bool {
    LOSE_RESPONSE.replace(false)
}

type Boundary = Box<dyn Fn(&'static str, &str)>;
thread_local! {
    static FAULT: Cell<Option<&'static str>> = const { Cell::new(None) };
    static BOUNDARY: RefCell<Option<Boundary>> = const { RefCell::new(None) };
    static COLLISION: RefCell<Option<crate::SourceId>> = const { RefCell::new(None) };
}
pub fn next_source(id: &crate::SourceId) {
    COLLISION.replace(Some(id.clone()));
}
pub(crate) fn take_source() -> Option<crate::SourceId> {
    COLLISION.take()
}
pub fn on_boundary(f: impl Fn(&'static str, &str) + 'static) {
    BOUNDARY.replace(Some(Box::new(f)));
}
pub(crate) fn boundary(stage: &'static str, key: &str) {
    BOUNDARY.with_borrow(|o| {
        if let Some(f) = o {
            f(stage, key)
        }
    })
}
pub fn fail_next(name: &'static str) {
    FAULT.set(Some(name));
}
pub(crate) fn inject(name: &'static str) -> Result<(), crate::Error> {
    if FAULT.get() == Some(name) {
        FAULT.set(None);
        return Err(if name == "commit_failed" {
            crate::Error::Unknown
        } else {
            crate::Error::Storage
        });
    }
    Ok(())
}
