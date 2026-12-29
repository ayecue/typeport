use super::PortReceiver;

pub struct ReceivedBatch<'a> {
    receiver: Option<&'a mut PortReceiver>,
    bytes: Vec<u8>,
}

impl<'a> ReceivedBatch<'a> {
    pub(super) fn new(receiver: &'a mut PortReceiver, bytes: Vec<u8>) -> Self {
        Self {
            receiver: Some(receiver),
            bytes,
        }
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn acknowledge(mut self) {
        if let Some(receiver) = self.receiver.take() {
            receiver.slot().acknowledge();
        }
    }
}

impl Drop for ReceivedBatch<'_> {
    fn drop(&mut self) {
        if let Some(receiver) = self.receiver.take() {
            receiver.slot().close_receiver();
        }
    }
}
