use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::Capabilities;
use duplex_transport::{
    CompletionMode, Driver, DriverCapabilities, Scheduler, StartError, Submission, WeakTransport,
};
use typecast_stream::OutboundRecord;

use super::link::LinkEnd;
use crate::WorkerFamily;

pub struct MemoryDriver<S: Scheduler, R> {
    end: LinkEnd<S>,
    connection_id_rng: RefCell<fastrand::Rng>,
    _attachment: R,
}

impl<S: Scheduler, R> MemoryDriver<S, R> {
    pub(super) fn new(end: LinkEnd<S>, seed: u64, attachment: R) -> Self {
        Self {
            end,
            connection_id_rng: RefCell::new(fastrand::Rng::with_seed(seed)),
            _attachment: attachment,
        }
    }
}

impl<S: Scheduler, R: DriverCapabilities<TransportKind = WorkerFamily>> Driver
    for MemoryDriver<S, R>
{
    type Scheduler = S;

    const CAPABILITIES: Capabilities = R::CAPABILITIES.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Tracked;
    const REPORTS_WRITE_FAILURES: bool = true;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        self.end.open(Rc::new(receiver))
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn queued_bytes(&self) -> usize {
        self.end.pending_bytes()
    }

    fn is_writable(&self) -> bool {
        self.end.pending_bytes() == 0
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        self.end.submit(batch.into_vec(), sequence)
    }

    fn scheduler(&self) -> &S {
        self.end.scheduler()
    }

    fn random_bytes(&self) -> [u8; 16] {
        let mut connection_id_rng = self.connection_id_rng.borrow_mut();

        std::array::from_fn(|_| connection_id_rng.u8(..))
    }

    fn pause(&self) {
        self.end.pause();
    }

    fn resume(&self) {
        self.end.resume();
    }

    fn handle_end(&self) {
        self.end.close();
    }
}
