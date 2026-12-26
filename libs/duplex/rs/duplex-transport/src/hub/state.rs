use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use slotmap::SlotMap;

use super::ScheduleTarget;
use super::cycle::{CYCLE_WORK, Cycle, CycleDepth};
use crate::keys::TransportId;

pub(crate) struct HubState {
    this: Weak<Self>,
    transports: RefCell<SlotMap<TransportId, Weak<dyn ScheduleTarget>>>,
    queue: RefCell<VecDeque<TransportId>>,
    incoming_count: Cell<usize>,
    depth: Cell<u32>,
    is_active: Cell<bool>,
    scheduled_transport: Cell<Option<TransportId>>,
}

impl HubState {
    pub(super) fn new(this: Weak<Self>) -> Self {
        Self {
            this,
            transports: RefCell::default(),
            queue: RefCell::default(),
            incoming_count: Cell::new(0),
            depth: Cell::new(0),
            is_active: Cell::new(false),
            scheduled_transport: Cell::new(None),
        }
    }

    pub(super) fn transport_count(&self) -> usize {
        self.transports.borrow().len()
    }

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

    pub(crate) fn enqueue(&self, transport: TransportId, joins: bool) {
        self.incoming_count.set(self.incoming_count.get() + 1);
        if joins {
            self.queue.borrow_mut().push_back(transport);
        }

        if self.depth.get() == 0 {
            self.schedule();
        }
    }

    pub(crate) fn release(&self, count: usize) {
        self.incoming_count
            .set(self.incoming_count.get().saturating_sub(count));
    }

    pub(crate) fn process_read_batch(&self) {
        let count = self.incoming_count.get();

        if self.depth.get() > 1
            || self.is_active.get()
            || self.scheduled_transport.get().is_some()
            || count == 0
        {
            return;
        }

        if count <= CYCLE_WORK {
            Cycle::run(self);
        } else {
            self.schedule();
        }
    }

    pub(crate) fn enter_cycle(&self) -> CycleDepth<'_> {
        CycleDepth::enter(self)
    }

    pub(crate) fn requeue(&self, transport: TransportId) {
        self.queue.borrow_mut().push_back(transport);
        if self.depth.get() == 0 {
            self.process_read_batch();
        }
    }

    pub(super) fn increment_depth(&self) {
        self.depth.set(self.depth.get() + 1);
    }

    pub(super) fn exit_cycle(&self) {
        let depth = self.depth.get() - 1;

        self.depth.set(depth);
        if depth == 0 && !self.is_active.get() && self.incoming_count.get() > 0 {
            self.schedule();
        }
    }

    pub(super) fn try_begin_activity(&self) -> bool {
        !self.is_active.replace(true)
    }

    pub(super) fn finish_activity(&self) {
        self.is_active.set(false);
        if self.incoming_count.get() > 0 {
            self.schedule();
        }
    }

    pub(super) fn pop_queued_transport(&self) -> Option<TransportId> {
        self.queue.borrow_mut().pop_front()
    }

    pub(super) fn push_queued_transport(&self, handle: TransportId) {
        self.queue.borrow_mut().push_back(handle);
    }

    pub(super) fn find_transport(&self, handle: TransportId) -> Option<Rc<dyn ScheduleTarget>> {
        self.transports.borrow().get(handle).and_then(Weak::upgrade)
    }

    fn schedule(&self) {
        if self.scheduled_transport.get().is_some() {
            return;
        }

        let (handle, transport) = loop {
            let Some(handle) = self.queue.borrow().front().copied() else {
                return;
            };

            if let Some(transport) = self.find_transport(handle) {
                break (handle, transport);
            }

            self.queue.borrow_mut().pop_front();
        };

        self.scheduled_transport.set(Some(handle));

        let this = Weak::clone(&self.this);

        transport.defer(Box::new(move || {
            if let Some(hub) = this.upgrade()
                && hub.scheduled_transport.get() == Some(handle)
            {
                hub.scheduled_transport.set(None);
                Cycle::run(&hub);
            }
        }));
    }
}
