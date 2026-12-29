use std::task::{Context, Poll};

use super::InputControl;
use crate::slot::PortSlot;

pub struct RelayReceiver(pub(in crate::relay) PortSlot);

impl RelayReceiver {
    #[must_use]
    pub fn control(&self) -> InputControl {
        InputControl(self.0.clone())
    }

    /// A returned batch blocks the sender until `InputControl::acknowledge`
    /// or shutdown. The task must also wake on completion of a deferred close.
    pub fn poll_receive(&mut self, cx: &Context<'_>) -> Poll<Option<Vec<u8>>> {
        self.0.poll_receive(cx)
    }

    pub fn register(&self, context: &Context<'_>) {
        self.0.register(context);
    }
}

impl Drop for RelayReceiver {
    fn drop(&mut self) {
        self.0.close_receiver();
    }
}
