use std::cell::Cell;
use std::rc::Rc;

use duplex_transport::{CompletionMode, Driver, Submission};
use typecast_stream::OutboundRecord;

use super::MemoryQueue;
use crate::ManualScheduler;

pub struct Memory {
    pub(super) queue: MemoryQueue,
    pub(super) remote_index: usize,
    pub(super) sequence: Cell<u64>,
}

impl Memory {
    pub fn sequence(&self) -> u64 {
        self.sequence.get()
    }

    pub fn complete_write(&self) {
        let transport = self.queue.0.peers.borrow()[1 - self.remote_index]
            .as_ref()
            .unwrap()
            .transport
            .clone();

        transport.complete_write(self.sequence());
    }
}

impl Driver for Memory {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: duplex_core::Capabilities = duplex_core::Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Tracked;

    fn start(
        &self,
        _: duplex_transport::WeakTransport<Self>,
    ) -> Result<(), duplex_transport::StartError> {
        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        self.sequence.set(sequence);

        let mut counts = self.queue.0.queued_bytes.get();

        if let Some(queued_bytes) = &mut counts[1 - self.remote_index] {
            *queued_bytes += batch.as_slice().len();
        }

        self.queue.0.queued_bytes.set(counts);
        self.queue
            .push(self.remote_index, Rc::from(batch.as_slice()));

        if self.queue.0.deferred_completion.get() == Some(1 - self.remote_index) {
            Submission::Pending
        } else {
            Submission::Complete
        }
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.queue.0.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn queued_bytes(&self) -> usize {
        self.queue.0.queued_bytes.get()[1 - self.remote_index].unwrap_or_default()
    }

    fn pause(&self) {
        self.queue.set_pause(1 - self.remote_index, true);
    }

    fn resume(&self) {
        self.queue.set_pause(1 - self.remote_index, false);
    }
}
