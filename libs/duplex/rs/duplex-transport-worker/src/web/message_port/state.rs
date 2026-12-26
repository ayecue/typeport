use std::cell::Cell;

use duplex_core::ErrorCode;
use duplex_transport::{FailureCategory, Submission};

pub(super) trait PortSink {
    fn detach_listeners(&self);
    fn post_ack(&self) -> bool;
    fn post_disconnect(&self, reason: ErrorCode);
    fn complete_write(&self, sequence: u64);
    fn fail_write(&self, sequence: u64, failure: FailureCategory);
    fn disconnect_transport(&self, reason: ErrorCode);
}

#[derive(Clone, Copy, Default)]
enum WriteState {
    #[default]
    Idle,
    Posting,
    Acknowledged,
    Pending(u64),
}

#[derive(Default)]
pub(super) struct PortState {
    pending_bytes: Cell<usize>,
    write: Cell<WriteState>,
    reads_paused: Cell<bool>,
    ack_pending: Cell<bool>,
    receiving: Cell<bool>,
    disconnected: Cell<bool>,
}

impl PortState {
    pub(super) fn queued_bytes(&self) -> usize {
        self.pending_bytes.get()
    }

    pub(super) fn is_writable(&self) -> bool {
        matches!(self.write.get(), WriteState::Idle)
    }

    pub(super) fn is_disconnected(&self) -> bool {
        self.disconnected.get()
    }

    pub(super) fn submit<S: PortSink>(
        &self,
        bytes: usize,
        sequence: u64,
        sink: &S,
        post_batch: impl FnOnce() -> bool,
    ) -> Submission {
        if self.disconnected.get() || !self.is_writable() {
            return Submission::Failed(ErrorCode::ConnectionLoss);
        }

        self.write.set(WriteState::Posting);
        self.pending_bytes.set(bytes);

        let posted = post_batch();

        if self.disconnected.get() {
            return Submission::Failed(ErrorCode::ConnectionLoss);
        }

        if !posted {
            self.disconnect(sink, true);
            sink.fail_write(sequence, FailureCategory::Write);

            return Submission::Failed(ErrorCode::ConnectionLoss);
        }

        if matches!(self.write.get(), WriteState::Acknowledged) {
            self.write.set(WriteState::Idle);
            self.pending_bytes.set(0);

            return Submission::Complete;
        }

        self.write.set(WriteState::Pending(sequence));

        Submission::Pending
    }

    pub(super) fn pause(&self) {
        if !self.disconnected.get() {
            self.reads_paused.set(true);
        }
    }

    pub(super) fn resume(&self, sink: &impl PortSink) {
        self.reads_paused.set(false);
        if self.disconnected.get() {
            return;
        }

        if self.ack_pending.replace(false) {
            self.acknowledge(sink);
        }
    }

    pub(super) fn handle_end(&self, sink: &impl PortSink) {
        self.disconnect(sink, true);
    }

    pub(super) fn disconnect(&self, sink: &impl PortSink, notify_peer: bool) {
        if self.disconnected.replace(true) {
            return;
        }

        self.ack_pending.set(false);
        self.write.set(WriteState::Idle);
        self.pending_bytes.set(0);
        sink.detach_listeners();
        if notify_peer {
            sink.post_disconnect(ErrorCode::ConnectionLoss);
        }
    }

    pub(super) fn handle_close(&self, sink: &impl PortSink) {
        self.handle_peer_disconnect(sink, ErrorCode::ConnectionLoss);
    }

    pub(super) fn handle_peer_disconnect(&self, sink: &impl PortSink, reason: ErrorCode) {
        if self.disconnected.get() {
            return;
        }

        self.disconnect(sink, false);
        sink.disconnect_transport(reason);
    }

    pub(super) fn handle_batch_received(&self, sink: &impl PortSink) {
        match self.write.get() {
            // The core accepts complete_write only after submit returns Pending.
            WriteState::Posting => self.write.set(WriteState::Acknowledged),
            WriteState::Pending(sequence) => {
                self.write.set(WriteState::Idle);
                self.pending_bytes.set(0);
                sink.complete_write(sequence);
            }
            WriteState::Idle | WriteState::Acknowledged => {}
        }
    }

    pub(super) fn handle_batch(&self, sink: &impl PortSink, receive: impl FnOnce()) {
        if self.disconnected.get() {
            return;
        }

        if self.ack_pending.get() || self.receiving.get() {
            self.disconnect(sink, true);
            sink.disconnect_transport(ErrorCode::ConnectionLoss);

            return;
        }

        let receiving = ReceivingGuard::enter(&self.receiving);

        receive();

        drop(receiving);

        if self.disconnected.get() {
            return;
        }

        if self.reads_paused.get() {
            self.ack_pending.set(true);
        } else {
            self.acknowledge(sink);
        }
    }

    fn acknowledge(&self, sink: &impl PortSink) {
        if !sink.post_ack() && !self.disconnected.get() {
            self.disconnect(sink, true);
            sink.disconnect_transport(ErrorCode::ConnectionLoss);
        }
    }
}

struct ReceivingGuard<'a>(&'a Cell<bool>);

impl<'a> ReceivingGuard<'a> {
    fn enter(flag: &'a Cell<bool>) -> Self {
        flag.set(true);

        Self(flag)
    }
}

impl Drop for ReceivingGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
