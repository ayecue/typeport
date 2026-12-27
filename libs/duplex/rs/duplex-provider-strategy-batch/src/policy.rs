use duplex_provider_strategy::{Catalog, Peer, ProviderSide};
use duplex_strategy::{SendContext, SendDescription};

use crate::Options;
use crate::pending::PendingPolicy;

pub struct Policy;

impl Policy {
    pub fn describe<P: Peer<Side = ProviderSide>>(context: SendContext) -> Option<SendDescription> {
        // Check the local catalog before mapping the ID to an earlier protocol version.
        if !P::SEND_REQUIREMENTS.is_empty()
            && context.message as usize >= P::SEND_REQUIREMENTS.len()
        {
            return None;
        }

        let encoding = PendingPolicy::encoding::<P>(&context)?;
        let options = Options::resolve(&context);

        Some(SendDescription {
            message: context.message,
            encoding,
            bundle: options.bundle,
            urgency: options.urgency,
            frame_limit: context.frame_limit,
            body_limit: Catalog::<P>::resolve_limit(context.validates, context.declared_limit),
        })
    }
}
