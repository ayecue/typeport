use duplex_client_strategy::{Catalog, ClientSide, Peer};
use duplex_strategy::{SendContext, SendDescription};

use crate::Options;
use crate::pending::PendingPolicy;

pub struct Policy;

impl Policy {
    pub fn describe<P: Peer<Side = ClientSide>>(context: SendContext) -> Option<SendDescription> {
        // Handwritten peers can omit the generated requirements table.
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

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
