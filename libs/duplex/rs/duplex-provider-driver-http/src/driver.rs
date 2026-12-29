use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::{Capabilities, ErrorCode};
use duplex_scheduler::TokioScheduler;
use duplex_transport::{
    CompletionMode, Driver, RecordCapacity, StartError, Submission, WeakTransport,
};
use typecast_stream::OutboundRecord;

use crate::session::Session;
use crate::{DownstreamMode, HTTP_STREAM_WINDOW};

pub struct HttpDriver<M: DownstreamMode> {
    client: Rc<Session>,
    scheduler: TokioScheduler,
    downstream: PhantomData<fn() -> M>,
}

impl<M: DownstreamMode> HttpDriver<M> {
    pub(crate) fn new(client: Rc<Session>) -> Self {
        Self {
            client,
            scheduler: TokioScheduler::new(),
            downstream: PhantomData,
        }
    }
}

impl<M: DownstreamMode> Driver for HttpDriver<M> {
    type Scheduler = TokioScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX.without(Capabilities::CLIENT);
    const COMPLETION: CompletionMode = CompletionMode::Untracked;
    const STREAM_WINDOW: u32 = HTTP_STREAM_WINDOW;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        if !self.client.can_start() {
            return Err(StartError(ErrorCode::ConnectionLoss));
        }

        let disconnect = receiver.clone();
        let resume = receiver.clone();

        self.client.connect(
            Box::new(move |batch| receiver.receive(batch)),
            Box::new(move || disconnect.handle_disconnect()),
            Box::new(move || resume.resume_writes()),
        );

        Ok(())
    }

    fn handle_end(&self) {
        self.client.finish();
    }

    fn transport_name(&self) -> &'static str {
        M::TRANSPORT
    }

    fn submit(&self, batch: OutboundRecord, _: u64) -> Submission {
        if !self.client.is_connected() {
            Submission::Failure(ErrorCode::ConnectionLoss)
        } else if self.client.send(batch.as_slice()) {
            Submission::Untracked
        } else {
            Submission::Failure(ErrorCode::Overload)
        }
    }

    fn queued_bytes(&self) -> usize {
        self.client.backlog().outstanding_bytes()
    }

    fn notifies_capacity(&self) -> bool {
        self.client.backlog().has_retained_records()
    }

    fn record_capacity(&self) -> Option<RecordCapacity> {
        self.client.backlog().capacity()
    }

    fn scheduler(&self) -> &TokioScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        duplex_tokio::RandomBytes::generate()
    }

    fn pause(&self) {
        self.client.read_gate.pause();
    }

    fn resume(&self) {
        self.client.read_gate.resume();
    }
}
