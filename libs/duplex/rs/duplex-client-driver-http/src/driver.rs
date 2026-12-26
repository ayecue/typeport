use std::cell::Cell;
use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::{Capabilities, ErrorCode};
use duplex_scheduler::Scheduler;
use duplex_transport::{CompletionMode, Driver, StartError, Submission, WeakTransport};
use duplex_transport_http::Records;
use futures_util::future::{AbortHandle, Abortable};
use typecast_stream::OutboundRecord;

use crate::connection::{Connection, Flow};
use crate::platform::Runtime;
use crate::{DownstreamMode, HTTP_STREAM_WINDOW, HttpOptions, OptionsError};

pub struct HttpDriver<M: DownstreamMode> {
    scheduler: Runtime,
    flow: Rc<Flow>,
    connection: Cell<Option<Connection>>,
    abort: Cell<Option<AbortHandle>>,
    mode: PhantomData<fn() -> M>,
}

impl<M: DownstreamMode> HttpDriver<M> {
    pub fn new(options: HttpOptions) -> Result<Self, OptionsError> {
        let limit = options.max_post_bytes;
        let connection = Connection::new(options, M::MODE)?;

        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            scheduler: Runtime::new(),
            #[cfg(target_arch = "wasm32")]
            scheduler: Runtime,
            flow: Rc::new(Flow::new(limit)),
            connection: Cell::new(Some(connection)),
            abort: Cell::default(),
            mode: PhantomData,
        })
    }

    fn stop(&self) {
        self.flow.close();
        if let Some(abort) = self.abort.take() {
            abort.abort();
        }

        self.connection.take();
    }
}

impl<M: DownstreamMode> Drop for HttpDriver<M> {
    fn drop(&mut self) {
        self.stop();
    }
}

impl<M: DownstreamMode> Driver for HttpDriver<M> {
    type Scheduler = Runtime;

    const CAPABILITIES: Capabilities = Capabilities::CLIENT.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Untracked;
    const RESERVED_HEADER_BYTES: usize = Records::HEADER_BYTES;
    const STREAM_WINDOW: u32 = HTTP_STREAM_WINDOW;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        let connection = self
            .connection
            .take()
            .ok_or(StartError(ErrorCode::ConnectionLoss))?;
        let (abort, registration) = AbortHandle::new_pair();

        self.abort.set(Some(abort));

        let flow = self.flow.clone();

        flow.start();
        self.scheduler.spawn(Box::pin(async move {
            match Abortable::new(connection.run(&flow, &receiver), registration).await {
                Ok(Err(reason)) => receiver.handle_disconnect_with_reason(reason),
                Ok(Ok(())) => receiver.handle_end_of_stream(),
                Err(_) => {}
            }
        }));

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        M::TRANSPORT
    }

    fn submit(&self, batch: OutboundRecord, _: u64) -> Submission {
        self.flow.submit(batch)
    }

    fn queued_bytes(&self) -> usize {
        self.flow.bytes()
    }

    fn is_writable(&self) -> bool {
        self.flow.is_writable()
    }

    fn notifies_capacity(&self) -> bool {
        self.queued_bytes() != 0
    }

    fn scheduler(&self) -> &Runtime {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        let mut bytes = [0; 16];

        getrandom::fill(&mut bytes).expect("system randomness");

        bytes
    }

    fn pause(&self) {
        self.flow.pause();
    }

    fn resume(&self) {
        self.flow.resume();
    }

    fn handle_end(&self) {
        self.stop();
    }
}
