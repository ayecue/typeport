use std::cell::RefCell;

use duplex_core::{Capabilities, Driver, Transport, WeakTransport};
use duplex_scheduler::Scheduler;
use typecast_stream::OutboundRecord;

pub struct MemoryDriver<S: Scheduler> {
    scheduler: S,
    peer: RefCell<Option<WeakTransport<Self>>>,
    connection_id_rng: RefCell<fastrand::Rng>,
}

impl<S: Scheduler> MemoryDriver<S> {
    #[must_use]
    pub fn create_pair(scheduler: S) -> (Transport<Self>, Transport<Self>) {
        let seed = u64::try_from(scheduler.now().as_nanos()).unwrap_or(u64::MAX);
        let first_transport = Transport::new(|_| Self {
            scheduler: scheduler.clone(),
            peer: RefCell::new(None),
            connection_id_rng: RefCell::new(fastrand::Rng::with_seed(seed)),
        });
        let second_transport = Transport::new(|_| Self {
            scheduler,
            peer: RefCell::new(Some(first_transport.downgrade())),
            connection_id_rng: RefCell::new(fastrand::Rng::with_seed(!seed)),
        });

        first_transport
            .driver()
            .peer
            .replace(Some(second_transport.downgrade()));

        (first_transport, second_transport)
    }
}

impl<S: Scheduler> Driver for MemoryDriver<S> {
    type Scheduler = S;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn send(&self, batch: OutboundRecord) {
        let Some(peer) = self.peer.borrow().clone() else {
            return;
        };
        let bytes = batch.into_vec();

        self.scheduler.defer(Box::new(move || peer.receive(bytes)));
    }

    fn scheduler(&self) -> &S {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        let mut connection_id_rng = self.connection_id_rng.borrow_mut();

        std::array::from_fn(|_| connection_id_rng.u8(..))
    }
}

impl<S: Scheduler> Drop for MemoryDriver<S> {
    fn drop(&mut self) {
        if let Some(peer) = self.peer.get_mut().take() {
            self.scheduler
                .defer(Box::new(move || peer.handle_disconnect()));
        }
    }
}
