use std::ops::Deref;

use duplex_channel::Channel;
use duplex_core::{Peer, ProviderSide};
use duplex_transport::Driver;
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::Codec;

/// A provider's view of its channel, which spans all clients that connect in turn. The
/// shared [`Channel`] sends messages, registers handlers and closes.
pub struct ProviderChannel<P: Peer<Side = ProviderSide>, D: Driver, C: Codec = Binary> {
    channel: Channel<P, D, C>,
}

impl<P: Peer<Side = ProviderSide>, D: Driver, C: Codec> ProviderChannel<P, D, C> {
    /// Captures the active session. A later connection requires a new sender.
    pub fn sender(&self) -> Result<crate::ProviderSender<P, D, C>, duplex_transport::Error>
    where
        C: Codec<Writer = BinaryWriter>,
    {
        crate::ProviderSender::new(&self.channel)
    }

    #[must_use]
    pub fn into_channel(self) -> Channel<P, D, C> {
        self.channel
    }
}

impl<P: Peer<Side = ProviderSide>, D: Driver, C: Codec> Deref for ProviderChannel<P, D, C> {
    type Target = Channel<P, D, C>;

    fn deref(&self) -> &Self::Target {
        &self.channel
    }
}

impl<P: Peer<Side = ProviderSide>, D: Driver, C: Codec> Clone for ProviderChannel<P, D, C> {
    fn clone(&self) -> Self {
        self.channel.clone().into()
    }
}

/// Restores the provider's view of a channel from [`duplex_channel::WeakChannel::upgrade`].
impl<P: Peer<Side = ProviderSide>, D: Driver, C: Codec> From<Channel<P, D, C>>
    for ProviderChannel<P, D, C>
{
    fn from(channel: Channel<P, D, C>) -> Self {
        Self { channel }
    }
}
