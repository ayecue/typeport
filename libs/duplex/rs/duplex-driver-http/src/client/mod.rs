mod backlog;
mod request;
mod transport_id;

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

pub(crate) use backlog::Backlog;
use bytes::Bytes;
use duplex_tokio::ReadGate;
pub(crate) use request::{ClientRequest, TransportClaim};
pub use request::{RECEIVED_HEADER, TRANSPORT_HEADER};
use tokio::sync::Notify;
use tokio::time::{self, Instant, MissedTickBehavior};
pub(crate) use transport_id::TransportId;
use typecast_stream::Record;

type Receive = Box<dyn Fn(Record)>;

pub(crate) struct Client {
    backlog: RefCell<Backlog>,
    batch_signal: Notify,
    last_response_batch: Cell<u64>,
    post_count: Cell<usize>,
    streams: Cell<usize>,
    is_active: Cell<bool>,
    idle_duration: Cell<Duration>,
    receive: RefCell<Option<Receive>>,
    disconnect: RefCell<Option<Box<dyn Fn()>>>,
    pub(crate) read_gate: ReadGate,
}

impl Client {
    pub(crate) fn new(max_backlog: usize) -> Self {
        Self {
            backlog: RefCell::new(Backlog::new(max_backlog)),
            batch_signal: Notify::new(),
            last_response_batch: Cell::new(0),
            post_count: Cell::new(0),
            streams: Cell::new(0),
            is_active: Cell::new(true),
            idle_duration: Cell::new(Duration::ZERO),
            receive: RefCell::default(),
            disconnect: RefCell::default(),
            read_gate: ReadGate::default(),
        }
    }

    pub(crate) fn connect(&self, receive: Receive, disconnect: Box<dyn Fn()>) {
        self.receive.replace(Some(receive));
        self.disconnect.replace(Some(disconnect));
    }

    pub(crate) fn receive(&self, batch: Record) {
        if let Some(receive) = &*self.receive.borrow() {
            receive(batch);
        }
    }

    pub(crate) fn disconnect(&self) {
        let disconnect = self.disconnect.borrow_mut().take();

        self.receive.replace(None);
        if let Some(disconnect) = disconnect {
            disconnect();
        }
    }

    pub(crate) fn send(&self, batch: &[u8]) {
        if self.backlog.borrow_mut().push(batch) {
            self.batch_signal.notify_waiters();
        }
    }

    pub(crate) fn backlog(&self) -> std::cell::Ref<'_, Backlog> {
        self.backlog.borrow()
    }

    pub(crate) fn acknowledge(&self, sequence: u64) {
        self.backlog.borrow_mut().acknowledge(sequence);
    }

    /// Allows lost batches to be retransmitted.
    pub(crate) fn rewind_last_batch(&self, last_batch: u64) {
        if last_batch < self.last_response_batch.get() {
            self.last_response_batch.set(last_batch);
        }
    }

    pub(crate) fn deliver_records(&self, last_batch: u64) -> Option<Bytes> {
        let backlog = self.backlog.borrow();
        let (records, last) = backlog.collect_records(last_batch)?;

        self.last_response_batch
            .set(self.last_response_batch.get().max(last));

        Some(Bytes::copy_from_slice(records))
    }

    pub(crate) async fn poll_records(&self, last_batch: u64, timeout: Duration) -> u64 {
        let deadline = Instant::now() + timeout;

        loop {
            let batch_wait = self.batch_signal.notified();
            let sequence_cursor = last_batch.max(self.last_response_batch.get());

            if self.post_count.get() == 0
                && self.backlog.borrow().has_pending_records(sequence_cursor)
            {
                return sequence_cursor;
            }

            if time::timeout_at(deadline, batch_wait).await.is_err() {
                return last_batch.max(self.last_response_batch.get());
            }
        }
    }

    pub(crate) async fn open_record_stream(&self, last_batch: u64, heartbeat: &mut time::Interval) {
        let mut batch_wait = pin!(self.batch_signal.notified());

        if self.backlog.borrow().has_pending_records(last_batch) {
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

    pub(crate) fn begin_post(&self) -> PostGuard<'_> {
        self.post_count.set(self.post_count.get() + 1);

        PostGuard(self)
    }

    pub(crate) fn begin_stream(&self) -> StreamGuard<'_> {
        self.streams.set(self.streams.get() + 1);

        StreamGuard(self)
    }

    pub(crate) fn note_request(&self) {
        self.is_active.set(true);
    }

    pub(crate) fn should_disconnect(&self, period: Duration, idle_timeout: Duration) -> bool {
        if self.is_active.replace(false) || self.streams.get() > 0 {
            self.idle_duration.set(Duration::ZERO);
        } else {
            self.idle_duration.set(self.idle_duration.get() + period);
        }

        self.backlog.borrow().is_overloaded() || self.idle_duration.get() > idle_timeout
    }
}

pub(crate) struct PostGuard<'c>(&'c Client);

impl Drop for PostGuard<'_> {
    fn drop(&mut self) {
        let client = self.0;

        client.post_count.set(client.post_count.get() - 1);
        client.batch_signal.notify_waiters();
    }
}

pub(crate) struct StreamGuard<'c>(&'c Client);

impl Drop for StreamGuard<'_> {
    fn drop(&mut self) {
        let client = self.0;

        client.streams.set(client.streams.get() - 1);
        client.note_request();
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
