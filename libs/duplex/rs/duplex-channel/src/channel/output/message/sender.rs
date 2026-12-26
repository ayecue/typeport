use std::rc::Weak;

use duplex_core::definition::{ErrorCode, Requirement, Violation};
use duplex_core::{ConnectionId, Message, Peer};
use duplex_strategy::{SendDescription, Urgency};
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::{Driver, Error};
use typecast_core::Codec;
use typedef_core::Validation;

use crate::binding::{Exchange, OutboundMessage};
use crate::channel::context::ExchangeContext;
use crate::channel::options::SendOptions;
use crate::channel::session::Session;
use crate::codec::{ErrorMapper, PendingBody};
use crate::exchange::{ExchangeIo, QueuedMessage};

pub(super) type HandleOf<M> = <<M as Message>::Exchange as Exchange>::Handle;

pub(in crate::channel) struct MessageSender<'a, P: Peer, D: Driver> {
    pub(super) exchange: ExchangeContext<'a, P, D>,
    urgency: Urgency,
}

impl<'a, P: Peer, D: Driver> MessageSender<'a, P, D> {
    pub(in crate::channel) fn new(exchange: ExchangeContext<'a, P, D>) -> Self {
        Self {
            exchange,
            urgency: Urgency::Ordinary,
        }
    }

    pub(in crate::channel) fn with_prompt(mut self) -> Self {
        self.urgency = Urgency::Prompt;

        self
    }

    pub(in crate::channel) fn send<C: Codec, M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        transport: &EndpointTransport<D>,
        body: &M,
        options: SendOptions,
        resolve_route: impl FnOnce() -> Result<Option<(ConnectionId, u64, Session)>, Error>,
        resolve_exchange_channel: impl FnOnce() -> Weak<dyn ExchangeIo>,
    ) -> Result<HandleOf<M>, Error> {
        // Validation may complete the initial handshake, but must never send
        // the value to a replacement session on the same listener.
        let retirement = self.exchange.lifecycle.last_retirement();

        if self.exchange.settings.validation.output {
            body.validate(&Validation::Any)
                .map_err(ErrorMapper::map_validation)?;
        }

        let route = resolve_route()?;

        if self.exchange.lifecycle.last_retirement() != retirement {
            return Err(self.exchange.end_error());
        }

        let session = route.as_ref().map(|(connection, generation, session)| {
            session.send_session(*connection, *generation)
        });
        let description = self.exchange.describe_send(
            session,
            M::ID,
            M::SINCE,
            M::REQUIREMENTS,
            options.bundle,
            self.urgency,
        )?;
        let handle = self.write::<C, M>(
            transport,
            body,
            description,
            route,
            resolve_exchange_channel,
        )?;

        if description.urgency == Urgency::Prompt
            && session.is_some_and(|target| self.exchange.is_live(target.generation))
        {
            transport.request_prompt_flush();
        }

        Ok(handle)
    }

    pub(super) fn encode_body<C: Codec, M: OutboundMessage<C>>(
        &self,
        body: &M,
        description: SendDescription,
    ) -> Result<QueuedMessage, Error> {
        if self.exchange.store.queue_len() >= self.exchange.settings.limits.queued_items {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let retirement = self.exchange.lifecycle.last_retirement();
        let bytes = body.encode_body()?;

        if self.exchange.lifecycle.last_retirement() != retirement {
            return Err(self.exchange.end_error());
        }

        if bytes.len() > description.body_limit {
            return Err(Error::Invalid(Violation {
                path: Vec::new(),
                requirement: Requirement::Limit,
            }));
        }

        Ok(QueuedMessage {
            body: PendingBody {
                body: bytes,
                since: M::SINCE,
                transcode: M::transcode,
            },
            bundle: description.bundle,
        })
    }

    pub(super) fn verify_preconnection(&self) -> Result<(), Error> {
        if let Some(reason) = self.exchange.controls.remote_close() {
            return Err(Error::ChannelEnd(reason));
        }

        if let Some(reason) = self.exchange.lifecycle.close_reason() {
            return Err(Error::ChannelEnd(reason));
        }

        Ok(())
    }
}
