use duplex_channel::endpoint::{
    EndpointPolicy, FailureDetail, Input, OpenControl, SessionDetail, SessionProposal, Transition,
    VersionTable,
};
use duplex_core::{ClientSide, ErrorCode, Peer, Protocol};

use super::HandshakeCodec;
use super::retry::RetryCounter;
use super::verification::Verification;
use crate::VersionRefusal;
use crate::failure::RefusalDetail;

/// One handshake attempt. Every retry sends the same ID and payload.
pub(crate) struct InitRequest<Pr: Protocol> {
    id: u32,
    payload: Vec<u8>,
    retries: RetryCounter,
    codec: HandshakeCodec<Pr>,
}

impl<Pr: Protocol> InitRequest<Pr> {
    const VERSIONS: VersionTable = VersionTable {
        version: Pr::VERSION,
        versions: Pr::VERSIONS,
    };

    pub(crate) fn new(id: u32, payload: Vec<u8>, codec: HandshakeCodec<Pr>) -> Self {
        Self {
            id,
            payload,
            retries: RetryCounter::default(),
            codec,
        }
    }

    fn create_version_detail(provider_core: u8) -> Option<FailureDetail> {
        let version_refusal = VersionRefusal::from_core(provider_core)?;

        Some(FailureDetail::new(RefusalDetail::<Pr> {
            refusal: None,
            version: Some(version_refusal),
        }))
    }

    fn open<P: Peer<Side = ClientSide>>(&self, transition: &Transition<'_, P>) {
        transition.open(&OpenControl {
            protocol: Pr::VERSION,
            fingerprint: Self::VERSIONS
                .find_fingerprint(Pr::VERSION.minor)
                .unwrap_or_default(),
            payload: &self.payload,
        });
    }
}

impl<P: Peer<Side = ClientSide>> EndpointPolicy<P> for InitRequest<P::Protocol> {
    fn initial_id(&self) -> u32 {
        self.id
    }

    fn start(&self, transition: &Transition<'_, P>) {
        self.open(transition);
    }

    fn check(&self, transition: &Transition<'_, P>, threshold: usize) {
        if self.retries.advance(threshold) {
            self.open(transition);
        } else {
            transition.fail(ErrorCode::Timeout, FailureDetail::default());
        }
    }

    fn create_core_mismatch_detail(&self, peer_core: u8) -> Option<FailureDetail> {
        Self::create_version_detail(peer_core)
    }

    fn receive(&self, transition: &Transition<'_, P>, input: Input<'_>) {
        if transition.connection().is_some() {
            return;
        }

        match input {
            // A provider with a different core major cannot decode the `Open`.
            Input::Listen => match transition
                .sender_core()
                .and_then(Self::create_version_detail)
            {
                Some(detail) => transition.fail(ErrorCode::VersionMismatch, detail),
                None => self.open(transition),
            },
            Input::Ack {
                id,
                core,
                protocol,
                fingerprint,
                deprecation,
                payload,
            } if id == self.id => {
                if !Verification::is_supported(Self::VERSIONS, core, protocol, fingerprint) {
                    transition.fail(ErrorCode::VersionMismatch, FailureDetail::default());

                    return;
                }

                match (self.codec.decode_ack)(payload) {
                    Ok(ack) => transition.install(SessionProposal {
                        codec: None,
                        deprecation: deprecation
                            .map(|note| (P::Protocol::VERSION, note.to_owned())),
                        detail: SessionDetail::new(ack),
                    }),
                    Err(_) => {
                        transition.fail(ErrorCode::MalformedMessage, FailureDetail::default());
                    }
                }
            }
            Input::Refuse {
                id,
                reason,
                core,
                protocol,
                majors,
                payload,
            } if id == self.id => {
                let refusal = if reason == ErrorCode::Denial {
                    (self.codec.decode_refusal)(payload).ok()
                } else {
                    None
                };
                let version = VersionRefusal::from_refusal(
                    reason,
                    core,
                    protocol,
                    majors,
                    P::Protocol::VERSION,
                );
                let detail = RefusalDetail::<P::Protocol> { refusal, version };

                transition.fail(reason, FailureDetail::new(detail));
            }
            _ => {}
        }
    }
}
