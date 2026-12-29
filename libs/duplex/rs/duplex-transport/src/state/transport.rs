use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::lifecycle::Startup;
use crate::dispatch::DispatchQueue;
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::hub::{Hub, HubState};
use crate::input::BatchInput;
use crate::keys::TransportId;
use crate::lifecycle::{EndMonitor, TransportSecurity};
use crate::output::TransportWriter;
use crate::{TransportEnd, TransportOptions};

pub(crate) struct TransportState<D: Driver> {
    pub(super) startup: Cell<Startup>,
    pub(super) this: Weak<Self>,
    pub(super) driver: D,
    pub(super) endpoints: EndpointTable,
    pub(super) writer: TransportWriter<D>,
    pub(super) input: BatchInput,
    pub(super) security: TransportSecurity,
    pub(super) dispatch: DispatchQueue,
    pub(super) hub: Rc<HubState>,
    pub(super) slot: Cell<Option<TransportId>>,
    pub(super) end_details: Cell<Option<TransportEnd>>,
    pub(super) pending_end: Cell<Option<EndMonitor>>,
    pub(super) events: Option<Rc<dyn crate::EventSink>>,
}

impl<D: Driver> TransportState<D> {
    pub(crate) fn new(this: Weak<Self>, driver: D, options: TransportOptions) -> Self {
        Self {
            startup: Cell::new(Startup::Ready),
            this,
            driver,
            endpoints: EndpointTable::default(),
            writer: TransportWriter::new(
                options.observer.as_deref(),
                options.ordered_strategy.as_deref(),
            ),
            input: BatchInput::default(),
            security: TransportSecurity::default(),
            dispatch: DispatchQueue::default(),
            hub: Rc::clone(Hub::current().state()),
            slot: Cell::new(None),
            end_details: Cell::new(None),
            pending_end: Cell::new(None),
            events: options.events.map(|factory| factory.create()),
        }
    }

    pub(crate) fn driver(&self) -> &D {
        &self.driver
    }

    pub(crate) fn downgrade(&self) -> Weak<Self> {
        Weak::clone(&self.this)
    }
}
