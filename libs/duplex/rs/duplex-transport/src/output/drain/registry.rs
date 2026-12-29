use std::cell::RefCell;
use std::task::Waker;

use slotmap::{DefaultKey, SlotMap};

use super::Drain;
use crate::lifecycle::Teardown;

#[derive(Default)]
pub(in crate::output) struct DrainRegistry {
    waiters: RefCell<SlotMap<DefaultKey, Waker>>,
}

impl DrainRegistry {
    pub(in crate::output) fn drain(&self) -> Drain<'_> {
        Drain {
            waiters: &self.waiters,
            key: None,
        }
    }

    pub(in crate::output) fn wake_all(&self) {
        if self.waiters.borrow().is_empty() {
            return;
        }

        let waiters: Vec<_> = self
            .waiters
            .borrow_mut()
            .drain()
            .map(|(_, waker)| waker)
            .collect();

        let mut teardown = Teardown::default();

        for waker in waiters {
            teardown.run(|| waker.wake());
        }

        teardown.finish();
    }
}
