use duplex_strategy::{DeliveryError, Strategy};

use crate::{Delivery, Peer, ProviderSide, Session, SnapshotMessage};

/// A sender retains one endpoint and cannot follow it into a later session.
pub trait Sender: Clone {
    type Peer: Peer<Side = ProviderSide>;
    type Error: From<DeliveryError>;

    fn session(&self) -> Result<Session<Self::Peer>, Self::Error>;
    fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Self::Error>;
    fn flush_delivery(&self) -> Result<(), Self::Error>;

    fn bind_delivery<M, S>(&self, options: S::Options) -> Result<(), Self::Error>
    where
        M: SnapshotMessage<Sender = Self::Peer>,
        S: Strategy,
        Self: Delivery<M>,
    {
        self.session()?.verify_snapshot::<M>()?;

        self.bind::<S>(options)
    }
}

#[cfg(test)]
#[path = "tests/sender.rs"]
mod tests;
