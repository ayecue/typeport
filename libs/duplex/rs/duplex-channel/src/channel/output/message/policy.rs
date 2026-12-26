use duplex_core::{MessageRequirementTable, Peer};
use duplex_strategy::{Encoding, SendContext, SendDescription, SendSession, Urgency};
use duplex_transport::{Bundle, Driver, Error};

use crate::channel::context::ExchangeContext;

impl<P: Peer, D: Driver> ExchangeContext<'_, P, D> {
    pub(super) fn describe_send(
        &self,
        session: Option<SendSession>,
        message: u32,
        since: u16,
        requirements: &MessageRequirementTable,
        bundle: Option<Bundle>,
        urgency: Urgency,
    ) -> Result<SendDescription, Error> {
        let context = SendContext {
            session,
            message,
            since,
            validates: self.settings.validation.output_limit,
            declared_limit: requirements.limit as usize,
            frame_limit: self.settings.max_message,
            default_bundle: self.settings.bundle,
            bundle,
            urgency,
        };
        let Some(policy) = self.output.batch.get() else {
            return Ok(context.describe_default());
        };
        let attempt = self.lifecycle.attempt();
        let description = policy(context);

        if !self.lifecycle.is_attempt(attempt) || self.controls.is_closing() {
            return Err(self.end_error());
        }

        let description = description.ok_or(Error::Unavailable)?;

        if description.message != message
            || (session.is_none() && description.encoding != Encoding::Pending)
            || description.frame_limit > context.frame_limit
            || (context.validates && description.body_limit > context.declared_limit)
        {
            return Err(Error::Unavailable);
        }

        Ok(description)
    }
}
