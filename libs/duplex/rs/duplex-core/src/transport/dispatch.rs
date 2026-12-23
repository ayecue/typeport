use std::time::Duration;

use duplex_scheduler::Scheduler;
use typecast_binary::BinaryWriter;

use super::TransportState;
use super::outbox::NextBatch;
use crate::TimerOf;
use crate::channel::Bundle;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::{FrameEncoder, Route};

const CAPACITY_RETRY: Duration = Duration::from_millis(10);

impl<D: Driver> TransportState<D> {
    pub(crate) fn has_capacity(&self) -> bool {
        self.outboxes
            .borrow()
            .has_capacity(self.driver.queued_bytes())
    }

    /// Polls because drivers don't report when their queued bytes decrease.
    pub(crate) fn schedule_capacity_retry(&self, task: impl FnOnce() + 'static) -> TimerOf<D> {
        self.driver
            .scheduler()
            .schedule_timeout(CAPACITY_RETRY, Box::new(task))
    }

    pub(crate) fn write(
        &self,
        route: Route,
        bundle: Bundle,
        minor: u16,
        max_frame: usize,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let full = {
            let queued_bytes = self.driver.queued_bytes();
            let mut outboxes = self.outboxes.borrow_mut();

            outboxes.write(route, bundle, minor, max_frame, queued_bytes, write)?;

            outboxes.is_full()
        };

        if full {
            self.flush();
        } else {
            self.defer_flush();
        }

        Ok(())
    }

    pub(crate) fn release(&self, route: Route) {
        self.outboxes.borrow_mut().aliases.release(route);
    }

    pub(crate) fn flush(&self) {
        self.has_pending_flush.set(false);
        if !self.can_send() {
            return;
        }

        let mut pass = std::mem::take(&mut *self.flush.borrow_mut());

        self.outboxes.borrow().begin_flush(&mut pass);
        loop {
            let mut batch = BinaryWriter::from_vec(self.batches.take(0));
            let next_batch = self.outboxes.borrow_mut().take_next(&mut pass, &mut batch);

            match next_batch {
                NextBatch::Ready { start } => {
                    if let Some(outbound_batch) = self.seal_outbound(batch.into_bytes(), start) {
                        self.driver.send(outbound_batch);
                    }
                }
                NextBatch::Failure => self.batches.release(batch.into_bytes()),
                NextBatch::Complete => {
                    self.batches.release(batch.into_bytes());
                    break;
                }
            }
        }

        self.outboxes.borrow_mut().end_flush();
        *self.flush.borrow_mut() = pass;
        if !self.outboxes.borrow().is_empty() {
            self.defer_flush();
        }
    }

    pub(crate) fn flush_all(&self) {
        while self.can_send() && !self.outboxes.borrow().is_empty() {
            self.flush();
        }
    }

    fn defer_flush(&self) {
        if self.has_pending_flush.replace(true) {
            return;
        }

        let this = self.downgrade();

        self.driver.scheduler().defer(Box::new(move || {
            if let Some(state) = this.upgrade() {
                state.flush();
            }
        }));
    }
}
