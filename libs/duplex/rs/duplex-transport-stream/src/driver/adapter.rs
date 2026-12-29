use std::cell::{Cell, OnceCell};
use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::{Capabilities, ErrorCode};
use duplex_scheduler::TokioScheduler;
use duplex_tokio::{RandomBytes, ReadGate};
use duplex_transport::{
    CompletionMode, Driver, DriverCapabilities, StartError, Submission, WeakTransport,
};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use typecast_binary::LengthEnvelope;
use typecast_stream::{OutboundRecord, RecordStream};

use super::preparation::StreamIo;

pub enum StreamFamily {}

pub struct StreamDriver<R: DriverCapabilities<TransportKind = StreamFamily>> {
    pub(super) roles: PhantomData<R>,
    pub(super) name: &'static str,
    pub(super) parts: Cell<Option<StreamIo>>,
    pub(super) tasks: Cell<Option<JoinSet<()>>>,
    pub(super) batches: OnceCell<mpsc::Sender<(u64, OutboundRecord)>>,
    pub(super) queued_bytes: Rc<Cell<usize>>,
    pub(super) scheduler: TokioScheduler,
    pub(super) gate: ReadGate,
    pub(super) ended: watch::Sender<bool>,
    #[cfg(all(unix, feature = "stdio"))]
    pub(super) saved_flags: Cell<Option<crate::stdio::SavedFlags>>,
}

impl<R: DriverCapabilities<TransportKind = StreamFamily>> StreamDriver<R> {
    /// After clean EOF, wait for deliveries preceding a peer Close to finish.
    pub fn await_disconnect(&self) -> impl Future<Output = ()> + 'static + use<R> {
        let mut receiver = self.ended.subscribe();

        async move {
            let _ = receiver.wait_for(|value| *value).await;
        }
    }
}

impl<R: DriverCapabilities<TransportKind = StreamFamily>> Driver for StreamDriver<R> {
    type Scheduler = TokioScheduler;

    const CAPABILITIES: Capabilities = R::CAPABILITIES.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Tracked;
    const REPORTS_WRITE_FAILURES: bool = true;
    const RESERVED_HEADER_BYTES: usize = RecordStream::<LengthEnvelope>::RESERVED_HEADER_BYTES;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        let parts = self
            .parts
            .take()
            .ok_or(StartError(ErrorCode::ClosedChannel))?;
        let (sender, batches) = mpsc::channel(1);
        // JoinSet aborts the writer if installing the reader unwinds.
        let mut tasks = JoinSet::new();

        tasks.spawn_local(Self::write(
            parts.writer,
            batches,
            Rc::clone(&self.queued_bytes),
            receiver.clone(),
        ));
        self.batches
            .set(sender)
            .map_err(|_| StartError(ErrorCode::ClosedChannel))?;
        tasks.spawn_local(Self::read(parts.reader, self.gate.clone(), receiver));
        self.tasks.set(Some(tasks));

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        self.name
    }

    fn is_writable(&self) -> bool {
        self.batches.get().is_some() && self.queued_bytes.get() == 0 && !*self.ended.borrow()
    }

    fn submit(&self, mut batch: OutboundRecord, sequence: u64) -> Submission {
        let Some(sender) = self.batches.get() else {
            return Submission::Failure(ErrorCode::ClosedChannel);
        };

        if *self.ended.borrow() {
            return Submission::Failure(ErrorCode::ClosedChannel);
        }

        if self.queued_bytes.get() != 0 {
            return Submission::Failure(ErrorCode::Overload);
        }

        RecordStream::<LengthEnvelope>::enclose(&mut batch);

        let length = batch.len();

        match sender.try_send((sequence, batch)) {
            Ok(()) => {
                self.queued_bytes.set(length);

                Submission::Pending
            }
            Err(mpsc::error::TrySendError::Full(_)) => Submission::Failure(ErrorCode::Overload),
            Err(mpsc::error::TrySendError::Closed(_)) => {
                Submission::Failure(ErrorCode::ConnectionLoss)
            }
        }
    }

    fn queued_bytes(&self) -> usize {
        self.queued_bytes.get()
    }

    fn notifies_capacity(&self) -> bool {
        self.queued_bytes.get() != 0
    }

    fn scheduler(&self) -> &TokioScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        RandomBytes::generate()
    }

    fn pause(&self) {
        self.gate.pause();
    }

    fn resume(&self) {
        self.gate.resume();
    }

    fn handle_end(&self) {
        self.gate.pause();
        self.tasks.take();
        self.queued_bytes.set(0);
        self.ended.send_replace(true);
        #[cfg(all(unix, feature = "stdio"))]
        self.saved_flags.take();
        self.parts.take();
    }
}
