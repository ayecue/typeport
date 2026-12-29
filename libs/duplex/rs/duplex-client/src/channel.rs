use std::ops::Deref;

use duplex_channel::{Channel, HookId};
use duplex_core::{ClientSide, Peer};
use duplex_transport::Driver;
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::Codec;

use crate::{ClientActive, ClientFailure, ClientState};

/// A client's view of its channel. The shared [`Channel`] sends messages, registers
/// handlers and closes; this type adds the decoded acknowledgment and refusal.
pub struct ClientChannel<P: Peer<Side = ClientSide>, D: Driver, C: Codec = Binary> {
    channel: Channel<P, D, C>,
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec> ClientChannel<P, D, C> {
    #[must_use]
    pub fn state(&self) -> ClientState<P::Protocol> {
        self.channel.state().into()
    }

    pub fn subscribe_ack(&self, hook: impl Fn(&ClientActive<P::Protocol>) + 'static) -> HookId {
        self.channel.subscribe_ack(ClientActive::adapt_hook(hook))
    }

    pub fn subscribe_failure(
        &self,
        hook: impl Fn(&ClientFailure<P::Protocol>) + 'static,
    ) -> HookId {
        self.channel
            .subscribe_failure(ClientFailure::adapt_hook(hook))
    }

    /// Captures the active session. A later connection requires a new sender.
    pub fn sender(&self) -> Result<crate::ClientSender<P, D, C>, duplex_transport::Error>
    where
        C: Codec<Writer = BinaryWriter>,
    {
        crate::ClientSender::new(&self.channel)
    }

    #[must_use]
    pub fn into_channel(self) -> Channel<P, D, C> {
        self.channel
    }
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec> Deref for ClientChannel<P, D, C> {
    type Target = Channel<P, D, C>;

    fn deref(&self) -> &Self::Target {
        &self.channel
    }
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec> Clone for ClientChannel<P, D, C> {
    fn clone(&self) -> Self {
        self.channel.clone().into()
    }
}

/// Restores the client's view of a channel from [`duplex_channel::WeakChannel::upgrade`].
impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec> From<Channel<P, D, C>>
    for ClientChannel<P, D, C>
{
    fn from(channel: Channel<P, D, C>) -> Self {
        Self { channel }
    }
}
