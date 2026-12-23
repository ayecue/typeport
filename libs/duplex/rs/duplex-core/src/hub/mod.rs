mod cycle;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::Duration;

use slotmap::SlotMap;

use crate::keys::TransportId;

pub(crate) struct ProcessResult {
    pub(crate) count: usize,
    pub(crate) has_next: bool,
    pub(crate) elapsed: Duration,
}

pub(crate) trait ScheduleTarget {
    fn process_next(&self, limit: usize, budget: Duration) -> ProcessResult;
    fn defer(&self, task: Box<dyn FnOnce()>);
}

#[derive(Clone)]
pub struct Hub(Rc<HubState>);

pub(crate) struct HubState {
    this: Weak<Self>,
    transports: RefCell<SlotMap<TransportId, Weak<dyn ScheduleTarget>>>,
    queue: RefCell<VecDeque<TransportId>>,
    incoming_count: Cell<usize>,
    depth: Cell<u32>,
    is_active: Cell<bool>,
    scheduled_transport: Cell<Option<TransportId>>,
}

thread_local! {
    static CURRENT: Rc<HubState> = Rc::new_cyclic(|this| HubState {
        this: Weak::clone(this),
        transports: RefCell::default(),
        queue: RefCell::default(),
        incoming_count: Cell::new(0),
        depth: Cell::new(0),
        is_active: Cell::new(false),
        scheduled_transport: Cell::new(None),
    });
}

impl Hub {
    #[must_use]
    pub fn current() -> Self {
        Self(CURRENT.with(Rc::clone))
    }

    #[must_use]
    pub fn transport_count(&self) -> usize {
        self.0.transports.borrow().len()
    }

    #[must_use]
    pub fn incoming_count(&self) -> usize {
        self.0.incoming_count()
    }

    pub(crate) fn state(&self) -> &Rc<HubState> {
        &self.0
    }
}

impl HubState {
    pub(crate) fn incoming_count(&self) -> usize {
        self.incoming_count.get()
    }

    pub(crate) fn register(&self, transport: Weak<dyn ScheduleTarget>) -> TransportId {
        self.transports.borrow_mut().insert(transport)
    }

    pub(crate) fn unregister(&self, transport: TransportId) {
        self.transports.borrow_mut().remove(transport);
        // A driver can drop its scheduler and all its deferred tasks on disconnect.
        if self.scheduled_transport.get() == Some(transport) {
            self.scheduled_transport.set(None);
            if self.incoming_count.get() > 0 {
                self.schedule();
            }
        }
    }

    fn find_transport(&self, handle: TransportId) -> Option<Rc<dyn ScheduleTarget>> {
        self.transports.borrow().get(handle).and_then(Weak::upgrade)
    }

    fn downgrade(&self) -> Weak<Self> {
        Weak::clone(&self.this)
    }
}
