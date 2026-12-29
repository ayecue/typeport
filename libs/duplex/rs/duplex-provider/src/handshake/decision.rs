use duplex_core::{ErrorCode, Protocol};

pub(crate) type HandshakeOutcome<Pr> =
    Result<<Pr as Protocol>::Ack, Result<<Pr as Protocol>::Refusal, ErrorCode>>;

type SettleCallback<Pr> = Box<dyn FnOnce(HandshakeOutcome<Pr>)>;

pub struct PendingConnection<Pr: Protocol> {
    settle: Option<SettleCallback<Pr>>,
}

impl<Pr: Protocol> PendingConnection<Pr> {
    pub(crate) fn new(settle: impl FnOnce(HandshakeOutcome<Pr>) + 'static) -> Self {
        Self {
            settle: Some(Box::new(settle)),
        }
    }

    pub fn accept(mut self, ack: Pr::Ack) {
        self.settle(Ok(ack));
    }

    pub fn deny(mut self, refusal: Pr::Refusal) {
        self.settle(Err(Ok(refusal)));
    }

    fn settle(&mut self, outcome: HandshakeOutcome<Pr>) {
        if let Some(settle) = self.settle.take() {
            settle(outcome);
        }
    }
}

impl<Pr: Protocol> Drop for PendingConnection<Pr> {
    fn drop(&mut self) {
        self.settle(Err(Err(ErrorCode::DroppedMessage)));
    }
}
