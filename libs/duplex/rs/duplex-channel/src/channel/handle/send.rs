use duplex_core::{Message, Peer};
use duplex_strategy::SendSession;
use duplex_transport::{Driver, Error};
use typecast_binary::BinaryWriter;
use typecast_core::Codec;

use super::Channel;
use crate::binding::{Exchange, OutboundMessage};
use crate::channel::{SendOptions, sender};

type HandleOf<M> = <<M as Message>::Exchange as Exchange>::Handle;

impl<P: Peer, D: Driver, C: Codec> Channel<P, D, C> {
    pub fn send<M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        message: &M,
    ) -> Result<HandleOf<M>, Error> {
        self.send_with(message, SendOptions::default())
    }

    pub fn send_with<M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        message: &M,
        options: SendOptions,
    ) -> Result<HandleOf<M>, Error> {
        let outcome = self
            .0
            .endpoint()
            .send::<C, M>(self.0.access(), message, options);

        if let Err(error) = &outcome {
            self.0.endpoint().record_error(error);
        }

        outcome
    }

    pub fn send_prompt<M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        message: &M,
    ) -> Result<HandleOf<M>, Error> {
        let outcome = self
            .0
            .endpoint()
            .send_prompt::<C, M>(self.0.access(), message);

        if let Err(error) = &outcome {
            self.0.endpoint().record_error(error);
        }

        outcome
    }

    /// Connection metadata for role-specific delivery extensions.
    pub fn send_session(&self) -> Result<SendSession, Error> {
        self.0.endpoint().send_session()
    }
}

impl<P: Peer, D: Driver, C: Codec<Writer = BinaryWriter>> Channel<P, D, C> {
    /// Role integration: every operation checks the original session, including its generation.
    #[doc(hidden)]
    pub fn delivery(&self) -> Result<sender::DeliverySender<'_, P, D, C>, Error> {
        sender::DeliverySender::new(self)
    }
}
