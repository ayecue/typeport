use std::cell::Cell;
use std::future::poll_fn;
use std::task::{Poll, Waker};

use duplex_core::ErrorCode;
use duplex_transport::Submission;
use duplex_transport_http::{Cursor, Records};
use typecast_stream::OutboundRecord;

#[derive(Default)]
pub(crate) struct Flow {
    pub(super) cursor: Cursor,
    limit: usize,
    active: Cell<bool>,
    paused: Cell<bool>,
    bytes: Cell<usize>,
    post: Cell<Option<OutboundRecord>>,
    // Both response readers are polled by the same local task.
    reader: Cell<Option<Waker>>,
    writer: Cell<Option<Waker>>,
}

impl Flow {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            ..Self::default()
        }
    }

    pub(crate) fn start(&self) {
        self.active.set(true);
    }

    pub(crate) fn close(&self) {
        self.active.set(false);
        self.post.take();
        self.bytes.set(0);
        self.writer.take();
        self.reader.take();
    }

    pub(crate) fn bytes(&self) -> usize {
        self.bytes.get()
    }

    pub(crate) fn is_writable(&self) -> bool {
        self.active.get() && self.bytes() == 0
    }

    pub(crate) fn submit(&self, mut batch: OutboundRecord) -> Submission {
        if !self.active.get() {
            return Submission::Failed(ErrorCode::ConnectionLoss);
        }

        if !self.is_writable() || Records::enclose(&mut batch).is_err() || batch.len() > self.limit
        {
            return Submission::Failed(ErrorCode::Overload);
        }

        self.bytes.set(batch.len());
        self.post.set(Some(batch));
        self.notify_writer();

        Submission::Untracked
    }

    pub(super) fn notify_writer(&self) {
        if let Some(waker) = self.writer.take() {
            waker.wake();
        }
    }

    pub(super) async fn next_post(&self, acknowledged: Option<u64>) -> Result<Vec<u8>, ErrorCode> {
        poll_fn(|cx| {
            if !self.active.get() {
                return Poll::Ready(Err(ErrorCode::ConnectionLoss));
            }

            if let Some(post) = self.post.take() {
                return Poll::Ready(Ok(post.into_vec()));
            }

            // A one-way stream may not produce any upstream Duplex traffic.
            if acknowledged.is_some_and(|last| last < self.cursor.sequence()) {
                return Poll::Ready(Ok(Vec::new()));
            }

            self.writer.set(Some(cx.waker().clone()));

            Poll::Pending
        })
        .await
    }

    pub(super) fn release(&self) {
        self.bytes.set(0);
    }

    pub(crate) fn pause(&self) {
        self.paused.set(true);
    }

    pub(crate) fn resume(&self) {
        self.paused.set(false);
        if let Some(waker) = self.reader.take() {
            waker.wake();
        }
    }

    pub(super) async fn wait(&self) -> Result<(), ErrorCode> {
        poll_fn(|cx| {
            if !self.active.get() {
                return Poll::Ready(Err(ErrorCode::ConnectionLoss));
            }

            if self.paused.get() {
                self.reader.set(Some(cx.waker().clone()));

                return Poll::Pending;
            }

            Poll::Ready(Ok(()))
        })
        .await
    }
}
