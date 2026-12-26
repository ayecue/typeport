use std::cell::{Cell, OnceCell};

use duplex_core::{Capabilities, ErrorCode};
use duplex_local_messaging::{Port, PortSender};
use duplex_scheduler::TokioScheduler;
use duplex_tokio::{RandomBytes, ReadGate};
use duplex_transport::{
    CompletionMode, Driver, DriverRoles, StartError, Submission, WeakTransport,
};
use typecast_stream::OutboundRecord;

use super::tasks::PortTasks;
use crate::WorkerFamily;

/// Carries batches over a native port. Start the transport on a Tokio `LocalSet`.
pub struct PortDriver<R: DriverRoles<Family = WorkerFamily>> {
    port: Cell<Option<Port>>,
    sender: Cell<Option<PortSender>>,
    transport: OnceCell<WeakTransport<Self>>,
    pending_bytes: Cell<usize>,
    tasks: PortTasks,
    gate: ReadGate,
    scheduler: TokioScheduler,
    _attachment: R,
}

impl<R: DriverRoles<Family = WorkerFamily>> PortDriver<R> {
    #[must_use]
    pub fn new(port: Port, attachment: R) -> Self {
        Self {
            port: Cell::new(Some(port)),
            sender: Cell::default(),
            transport: OnceCell::new(),
            pending_bytes: Cell::default(),
            tasks: PortTasks::default(),
            gate: ReadGate::default(),
            scheduler: TokioScheduler::new(),
            _attachment: attachment,
        }
    }

    pub(super) fn finish_write(&self, sender: PortSender) {
        self.pending_bytes.set(0);
        self.sender.set(Some(sender));
    }
}

impl<R: DriverRoles<Family = WorkerFamily>> Driver for PortDriver<R> {
    type Scheduler = TokioScheduler;

    const CAPABILITIES: Capabilities = R::CAPABILITIES.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Tracked;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        let Some(port) = self.port.take() else {
            return Err(StartError(ErrorCode::ConnectionLoss));
        };
        let (sender, input) = port.split();

        self.sender.set(Some(sender));
        self.tasks
            .start_reads(input, self.gate.clone(), receiver.clone());

        let _ = self.transport.set(receiver);

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "port"
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        let (Some(transport), Some(sender)) = (self.transport.get(), self.sender.take()) else {
            return Submission::Failed(ErrorCode::ConnectionLoss);
        };

        self.pending_bytes.set(batch.len());
        self.tasks
            .start_write(sender, batch, sequence, transport.clone());

        Submission::Pending
    }

    fn is_writable(&self) -> bool {
        self.pending_bytes.get() == 0
    }

    fn queued_bytes(&self) -> usize {
        self.pending_bytes.get()
    }

    fn pause(&self) {
        self.gate.pause();
    }

    fn resume(&self) {
        self.gate.resume();
    }

    fn handle_end(&self) {
        // A final Close can still wait for the port. Its task releases the sender.
        self.tasks.stop_reads();
        self.port.take();
        self.sender.take();
        self.pending_bytes.set(0);
    }

    fn scheduler(&self) -> &TokioScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        RandomBytes::generate()
    }
}
