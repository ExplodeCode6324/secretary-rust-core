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
