use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::{Capabilities, Driver};
use duplex_scheduler::TokioScheduler;
use typecast_stream::OutboundRecord;

use crate::client::Client;
use crate::downstream::DownstreamMode;

/// Chosen to reduce credit requests.
pub const HTTP_STREAM_WINDOW: u32 = 16 * 1024;

pub struct HttpDriver<M: DownstreamMode> {
    client: Rc<Client>,
    scheduler: TokioScheduler,
    downstream: PhantomData<fn() -> M>,
}

impl<M: DownstreamMode> HttpDriver<M> {
    pub(crate) fn new(client: Rc<Client>) -> Self {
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
    const STREAM_WINDOW: u32 = HTTP_STREAM_WINDOW;

    fn transport_name(&self) -> &'static str {
        M::TRANSPORT
    }

    fn send(&self, batch: OutboundRecord) {
        self.client.send(batch.as_slice());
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
