use std::rc::Rc;

use duplex_channel::endpoint::{AckControl, SessionProposal};
use duplex_core::{ErrorCode, Protocol};

use super::{Candidate, EncodedRefusal, HandshakeCodec, HandshakeOutcome};

/// An encoded `Ack` and the session it announces. A commit that waits for capacity reuses both.
pub(crate) struct Acknowledgment {
    pub(crate) control: Rc<AckControl>,
    pub(crate) proposal: SessionProposal,
}

pub(crate) enum Acceptance<Pr: Protocol> {
    Decision(Candidate, HandshakeOutcome<Pr>),
    Reply(Acknowledgment),
}

impl<Pr: Protocol> Acceptance<Pr> {
    pub(crate) fn encode_outcome(
        outcome: HandshakeOutcome<Pr>,
        codec: &HandshakeCodec<Pr>,
    ) -> Result<Vec<u8>, EncodedRefusal> {
        match outcome {
            Ok(ack) => (codec.encode_ack)(&ack)
                .map_err(|_| EncodedRefusal::new(ErrorCode::MalformedMessage)),
            Err(Ok(refusal)) => Err((codec.encode_refusal)(&refusal).map_or_else(
                |_| EncodedRefusal::new(ErrorCode::MalformedMessage),
                EncodedRefusal::from_denial,
            )),
            Err(Err(reason)) => Err(EncodedRefusal::new(reason)),
        }
    }
}
