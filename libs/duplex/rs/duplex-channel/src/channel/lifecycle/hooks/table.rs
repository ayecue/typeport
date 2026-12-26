use std::cell::RefCell;
use std::rc::Rc;

use slotmap::SlotMap;

use crate::keys::HookKey;

pub(super) struct HookTable<L: ?Sized> {
    listeners: RefCell<SlotMap<HookKey, Rc<L>>>,
}

impl<L: ?Sized> Default for HookTable<L> {
    fn default() -> Self {
        Self {
            listeners: RefCell::default(),
        }
    }
}

impl<L: ?Sized> HookTable<L> {
    pub(super) fn add(&self, listener: Rc<L>) -> HookKey {
        self.listeners.borrow_mut().insert(listener)
    }

    pub(super) fn remove(&self, handle: HookKey) {
        self.listeners.borrow_mut().remove(handle);
    }

    pub(super) fn snapshot(&self) -> Vec<Rc<L>> {
        self.listeners.borrow().values().cloned().collect()
    }
}
