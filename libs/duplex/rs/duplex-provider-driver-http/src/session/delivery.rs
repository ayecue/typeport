use std::future::poll_fn;
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use bytes::Bytes;
use tokio::time::{self, Instant, MissedTickBehavior};

use super::{Backlog, Session};

const POLL_RELEASE_INTERVAL: Duration = Duration::from_millis(100);

impl Session {
    pub(crate) fn send(&self, batch: &[u8]) -> bool {
        let success = self.backlog.borrow_mut().push(batch);

        if !success {
            // Core ends the transport with the submission error before the next sweep.
            self.connection.take();
            self.read_gate.resume();
        }

        self.batch_signal.notify_waiters();

        success
    }

    pub(crate) fn backlog(&self) -> std::cell::Ref<'_, Backlog> {
        self.backlog.borrow()
    }

    pub(crate) fn acknowledge(&self, sequence: u64) {
        let released = {
            let mut backlog = self.backlog.borrow_mut();
            let released = backlog.acknowledge(sequence);

            backlog.record_handoff(sequence);

            released
        };

        if released {
            self.resume_writes();
        }
    }

    pub(crate) fn record_handoff(&self, sequence: u64) {
        if self.backlog.borrow_mut().record_handoff(sequence) {
            self.resume_writes();
        }
    }

    /// Allows lost batches to be retransmitted.
    pub(crate) fn rewind_last_batch(&self, last_batch: u64) {
        if last_batch < self.last_response_batch.get() {
            self.last_response_batch.set(last_batch);
        }
    }

    pub(crate) fn deliver_records(&self, last_batch: u64) -> Option<Bytes> {
        let (records, last) = {
            let backlog = self.backlog.borrow();
            let (records, last) = backlog.collect_records(last_batch)?;

            (Bytes::copy_from_slice(records), last)
        };

        if last > self.last_response_batch.get() {
            self.last_response_batch.set(last);
            self.next_poll_release
                .set(Instant::now() + POLL_RELEASE_INTERVAL);
        }

        self.record_handoff(last);

        Some(records)
    }

    pub(crate) async fn poll_records(&self, last_batch: u64, timeout: Duration) -> u64 {
        let deadline = Instant::now() + timeout;

        loop {
            let batch_wait = self.batch_signal.notified();
            let last_response = self.last_response_batch.get();
            let cursor = last_batch.max(last_response);
            let now = Instant::now();

            if self.ended.get() || self.backlog().is_overloaded() || now >= deadline {
                return cursor;
            }

            let can_respond = self.post_count.get() == 0 || self.read_gate.is_paused();

            if can_respond && self.backlog().has_pending_records(cursor) {
                return cursor;
            }

            // A poll opened before a POST response cannot acknowledge that response.
            let wake_at = if can_respond && self.backlog().needs_acknowledgement(last_response) {
                let release = self.next_poll_release.get();

                if now >= release {
                    self.next_poll_release.set(now + POLL_RELEASE_INTERVAL);

                    return cursor;
                }

                deadline.min(release)
            } else {
                deadline
            };

            let _ = time::timeout_at(wake_at, batch_wait).await;
        }
    }

    pub(crate) async fn wait_for_input(&self) {
        if self.read_gate.is_paused() && self.backlog().has_retained_records() {
            self.batch_signal.notify_waiters();
        }

        self.read_gate.wait().await;
    }

    // The client serializes POSTs. A fresh GET can acknowledge records while a POST waits.
    pub(crate) fn should_release_stream(&self, last_batch: u64) -> bool {
        self.post_count.get() != 0
            && self.read_gate.is_paused()
            && self.backlog().needs_acknowledgement(last_batch)
    }

    pub(crate) async fn open_record_stream(&self, last_batch: u64, heartbeat: &mut time::Interval) {
        let mut batch_wait = pin!(self.batch_signal.notified());

        if self.ended.get()
            || self.backlog.borrow().is_overloaded()
            || self.backlog.borrow().has_pending_records(last_batch)
            || self.should_release_stream(last_batch)
        {
            return;
        }

        poll_fn(|context| {
            if batch_wait.as_mut().poll(context).is_ready()
                || heartbeat.poll_tick(context).is_ready()
            {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    pub(crate) fn create_heartbeat(period: Duration) -> time::Interval {
        let mut ticks = time::interval_at(Instant::now() + period, period);

        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

        ticks
    }
}
