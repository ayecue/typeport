use duplex_client_strategy::{ClientSide, Peer, Session};
use duplex_strategy::{Encoding, SendContext};

pub(super) struct PendingPolicy;

impl PendingPolicy {
    pub(super) fn encoding<P: Peer<Side = ClientSide>>(context: &SendContext) -> Option<Encoding> {
        let Some(target) = context.session else {
            return Some(Encoding::Pending);
        };

        Session::new(target)
            .supports::<P>(context.since)
            .then_some(Encoding::Native)
    }
}
