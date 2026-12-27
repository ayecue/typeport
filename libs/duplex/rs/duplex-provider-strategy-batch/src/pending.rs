use duplex_provider_strategy::{Catalog, Peer, ProviderSide, Session};
use duplex_strategy::{Encoding, SendContext};

pub(super) struct PendingPolicy;

impl PendingPolicy {
    pub(super) fn encoding<P: Peer<Side = ProviderSide>>(
        context: &SendContext,
    ) -> Option<Encoding> {
        let Some(target) = context.session else {
            return Some(Encoding::Pending);
        };

        // A conversion maps message IDs as well as payloads. The native minor
        // says nothing about availability in an older major.
        if !target.native && target.major < Catalog::<P>::MAJOR {
            return Some(Encoding::Convert);
        }

        Session::new(target)
            .supports::<P>(context.since)
            .then_some(Encoding::Native)
    }
}
