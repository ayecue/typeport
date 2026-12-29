use duplex_channel::endpoint::{Commit, Transition};
use duplex_core::{ErrorCode, Peer, Protocol, ProviderSide};

use super::Listener;
use crate::handshake::{Acceptance, Acknowledgment, EncodedRefusal};

impl<Pr: Protocol> Listener<Pr> {
    /// Returns the work that remains when the writer has no capacity.
    pub(super) fn finish<P: Peer<Side = ProviderSide, Protocol = Pr>>(
        &self,
        transition: &Transition<'_, P>,
        work: Acceptance<Pr>,
    ) -> Option<Acceptance<Pr>> {
        let acknowledgment = match work {
            Acceptance::Reply(acknowledgment) => acknowledgment,
            Acceptance::Decision(candidate, outcome) => {
                if !transition.has_capacity() {
                    return Some(Acceptance::Decision(candidate, outcome));
                }

                match Acceptance::encode_outcome(outcome, &self.codec) {
                    Ok(payload) => {
                        let payload = if let Some(session) = candidate.session() {
                            match session.migrate_ack(&payload, candidate.protocol().minor) {
                                Ok(bytes) => bytes,
                                Err(code) => {
                                    self.refuse(
                                        transition,
                                        self.claim.open_id(),
                                        EncodedRefusal::new(code),
                                    );

                                    return None;
                                }
                            }
                        } else {
                            payload
                        };

                        candidate.prepare(payload, transition.random_bytes()?)
                    }
                    Err(refusal) => {
                        let refusal = if refusal.is_denial()
                            && let Some(session) = candidate.session()
                        {
                            match session
                                .migrate_refusal(refusal.payload(), candidate.protocol().minor)
                            {
                                Ok(bytes) => refusal.with_payload(bytes),
                                Err(code) => EncodedRefusal::new(code),
                            }
                        } else {
                            refusal
                        };

                        self.refuse(transition, self.claim.open_id(), refusal);

                        return None;
                    }
                }
            }
        };

        self.commit(transition, acknowledgment)
            .map(Acceptance::Reply)
    }

    fn commit<P: Peer<Side = ProviderSide, Protocol = Pr>>(
        &self,
        transition: &Transition<'_, P>,
        acknowledgment: Acknowledgment,
    ) -> Option<Acknowledgment> {
        let open_id = self.claim.open_id();

        self.replay.store(open_id, &acknowledgment.control);

        match transition.commit(&acknowledgment.control, &acknowledgment.proposal) {
            Commit::Valid | Commit::Stale => None,
            Commit::WaitForCapacity => Some(acknowledgment),
            Commit::EncodingFailure => {
                let refusal = EncodedRefusal::new(ErrorCode::MalformedMessage);

                self.output.refuse(
                    transition,
                    open_id,
                    refusal.into_control::<Pr>(vec![Pr::VERSION.major]),
                );

                None
            }
        }
    }
}
