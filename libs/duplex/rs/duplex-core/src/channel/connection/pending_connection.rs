use crate::definition::ErrorCode;
use crate::protocol::Protocol;

pub(crate) type OpenOutcome<Pr> =
    Result<<Pr as Protocol>::Ack, Result<<Pr as Protocol>::Refusal, ErrorCode>>;

type SettleCallback<Pr> = Box<dyn FnOnce(OpenOutcome<Pr>)>;

pub struct PendingConnection<Pr: Protocol> {
    settle: Option<SettleCallback<Pr>>,
}

impl<Pr: Protocol> PendingConnection<Pr> {
    pub(crate) fn new(settle: impl FnOnce(OpenOutcome<Pr>) + 'static) -> Self {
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

    fn settle(&mut self, outcome: OpenOutcome<Pr>) {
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
