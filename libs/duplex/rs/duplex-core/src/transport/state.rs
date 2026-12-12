use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler};
use typecast_stream::OutboundPool;

use super::Endpoint;
use super::aliases::RemoteAliasTable;
use super::endpoints::EndpointTable;
use super::outbox::{FlushState, OutboxContainer};
use super::security::TransportSecurity;
use super::work_queue::WorkQueue;
use crate::definition::{ErrorCode, Role};
use crate::driver::Driver;
use crate::hub::{Hub, HubState, ProcessResult, ScheduleTarget};
use crate::keys::{EndpointId, TransportId};

pub(crate) struct TransportState<D: Driver> {
    pub(super) this: Weak<Self>,
    pub(super) driver: D,
    endpoints: EndpointTable,
    pub(super) remote_aliases: RefCell<RemoteAliasTable>,
    pub(super) outboxes: RefCell<OutboxContainer>,
    pub(super) batches: Rc<OutboundPool>,
    pub(super) flush: RefCell<FlushState>,
    pub(super) has_pending_flush: Cell<bool>,
    pub(super) security: TransportSecurity,
    pub(super) work_queue: WorkQueue,
    pub(super) hub: Rc<HubState>,
    slot: Cell<Option<TransportId>>,
    pub(super) reason: Cell<Option<ErrorCode>>,
}

impl<D: Driver> TransportState<D> {
    pub(super) fn new(this: Weak<Self>, driver: D) -> Self {
        Self {
            this,
            driver,
            endpoints: EndpointTable::default(),
            remote_aliases: RefCell::default(),
            outboxes: RefCell::new(OutboxContainer::with_capacity(D::RESERVED_HEADER_BYTES)),
            batches: Rc::default(),
            flush: RefCell::default(),
            has_pending_flush: Cell::new(false),
            security: TransportSecurity::default(),
            work_queue: WorkQueue::default(),
            hub: Rc::clone(Hub::current().state()),
            slot: Cell::new(None),
            reason: Cell::new(None),
        }
    }

    pub(super) fn register(self: &Rc<Self>) {
        let this: Weak<dyn ScheduleTarget> = Rc::downgrade(self) as Weak<dyn ScheduleTarget>;

        self.slot.set(Some(self.hub.register(this)));
    }

    pub(super) fn slot(&self) -> TransportId {
        self.slot
            .get()
            .expect("a transport registers with its hub when made")
    }

    pub(crate) fn driver(&self) -> &D {
        &self.driver
    }

    pub(crate) fn downgrade(&self) -> Weak<Self> {
        Weak::clone(&self.this)
    }

    pub(crate) fn reason(&self) -> Option<ErrorCode> {
        self.reason.get()
    }

    pub(crate) fn end(&self, reason: ErrorCode) {
        if self.reason.get().is_some() {
            return;
        }

        self.reason.set(Some(reason));
        self.remote_aliases.borrow_mut().clear();
        self.outboxes.borrow_mut().clear();
        self.clear_work_queue();
        for endpoint in self.endpoints() {
            match reason {
                ErrorCode::ConnectionLoss => endpoint.handle_disconnect(),
                reason => endpoint.close(reason),
            }
        }
    }

    pub(crate) fn attach<E: Endpoint + 'static>(
        &self,
        channel: u32,
        role: Role,
        endpoint: impl FnOnce(EndpointId) -> Rc<E>,
    ) -> Rc<E> {
        self.endpoints.attach(channel, role, endpoint)
    }

    pub(crate) fn has_endpoint(&self, channel: u32, role: Role) -> bool {
        self.endpoints.find(channel, role).is_some()
    }

    pub(crate) fn detach(&self, handle: EndpointId) {
        self.endpoints.detach(handle);
    }

    pub(crate) fn find_endpoint(&self, channel: u32, role: Role) -> Option<Rc<dyn Endpoint>> {
        self.endpoints.find(channel, role)
    }

    pub(crate) fn resolve_endpoint(&self, handle: EndpointId) -> Option<Rc<dyn Endpoint>> {
        self.endpoints.endpoint(handle)
    }

    pub(crate) fn endpoints(&self) -> Vec<Rc<dyn Endpoint>> {
        self.endpoints.collect_endpoints()
    }
}

impl<D: Driver> ScheduleTarget for TransportState<D> {
    fn process_next(&self, limit: usize) -> ProcessResult {
        Self::process_next(self, limit)
    }

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.driver.scheduler().defer(task);
    }

    fn current_time(&self) -> Duration {
        self.driver.scheduler().now()
    }
}

impl<D: Driver> Drop for TransportState<D> {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.get() {
            self.hub.unregister(slot);
        }
    }
}
