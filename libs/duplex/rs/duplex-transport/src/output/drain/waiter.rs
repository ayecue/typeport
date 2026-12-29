use std::cell::RefCell;
use std::task::Waker;

use slotmap::{DefaultKey, SlotMap};

pub(crate) struct Drain<'a> {
    pub(super) waiters: &'a RefCell<SlotMap<DefaultKey, Waker>>,
    pub(super) key: Option<DefaultKey>,
}

impl Drain<'_> {
    pub(crate) fn register(&mut self, waker: &Waker) {
        let mut waiters = self.waiters.borrow_mut();

        if let Some(waiter) = self.key.and_then(|key| waiters.get_mut(key)) {
            waiter.clone_from(waker);
        } else {
            self.key = Some(waiters.insert(waker.clone()));
        }
    }
}

impl Drop for Drain<'_> {
    fn drop(&mut self) {
        if let Some(key) = self.key {
            self.waiters.borrow_mut().remove(key);
        }
    }
}
