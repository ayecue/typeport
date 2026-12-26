#![forbid(unsafe_code)]

mod grants;
mod queue;

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Instant;
use std::{io, thread};

use queue::Queue;

use super::batch::Batch;
use super::sampler::Sampler;

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Full,
    Failed,
    Disabled,
    Idle,
    Skipped,
    Submitted,
}

#[derive(Clone, Copy, Default)]
pub struct Summary {
    pub failures: usize,
    pub discarded: usize,
    pub outstanding: usize,
}

#[derive(Clone)]
pub struct ExportWorker {
    queue: Arc<Queue>,
    wake: SyncSender<()>,
    reader_limit: usize,
}

impl ExportWorker {
    pub fn start(
        owners: usize,
        slots: usize,
        reader_limit: usize,
        initialize: impl FnOnce() + Send + 'static,
        emit: impl FnMut(&Batch) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        if slots == 0 || slots > owners || reader_limit == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected 1 <= slots <= owners and a positive reader limit",
            ));
        }

        let queue = Arc::new(Queue::new(owners, slots)?);
        // One wake per outstanding batch plus one for shutdown with live senders.
        let (wake, receiver) = sync_channel(slots + 1);
        let shared = Arc::clone(&queue);

        thread::Builder::new()
            .name("duplex export".into())
            .spawn(move || shared.run(&receiver, initialize, emit))?;

        Ok(Self {
            queue,
            wake,
            reader_limit,
        })
    }

    pub fn register(&self) -> Result<Sampler, Status> {
        self.queue.check()?;

        let slot = self
            .queue
            .owners
            .iter()
            .position(grants::Slot::register)
            .ok_or(Status::Full)?;
        let owner = Owner {
            worker: self.clone(),
            slot,
            deferred: None,
        };

        owner.check()?;

        #[allow(deprecated, reason = "AtomicU64::try_update requires Rust 1.95")]
        let id = self
            .queue
            .identity
            .fetch_update(SeqCst, SeqCst, |id| id.checked_add(1))
            .map_err(|_| Status::Full)?;

        Ok(Sampler::new(owner, id))
    }

    pub async fn shutdown(&self, deadline: Instant) -> Summary {
        self.queue.shutdown(&self.wake, deadline).await
    }
}

pub(super) struct Owner {
    worker: ExportWorker,
    slot: usize,
    deferred: Option<(u64, usize)>,
}

impl Owner {
    pub fn check(&self) -> Result<(), Status> {
        self.worker.queue.check()
    }

    pub fn reader_limit(&self) -> usize {
        self.worker.reader_limit
    }

    pub fn submit(&mut self, capture: impl FnOnce() -> Batch) -> Status {
        let queue = &self.worker.queue;

        if self.check().is_err() {
            return Status::Failed;
        }

        if !queue.owners[self.slot].request() {
            return Status::Skipped;
        }

        let Ok(mut state) = queue.state.try_lock() else {
            return Status::Skipped;
        };

        if self.check().is_err() {
            return Status::Failed;
        }

        if state.summary.outstanding == queue.slots
            || !state
                .rotation
                .grant(&queue.owners, self.slot, &mut self.deferred)
        {
            return Status::Skipped;
        }

        // Capture copies a bounded number of samples under the same lock
        // as dequeue and shutdown so neither can interrupt the handoff.
        let batch = capture();

        if self.worker.wake.try_send(()).is_err() {
            state.summary.discarded += 1;
            queue.owners[self.slot].release();

            return Status::Failed;
        }

        state.pending.push_back((self.slot, batch));
        state.summary.outstanding += 1;

        Status::Submitted
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.worker.queue.owners[self.slot].retire();
    }
}
