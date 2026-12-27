use duplex_strategy::{DeliveryStatus, Strategy};

use crate::{Sender, SnapshotMessage};

/// The role implements this only for values supported by the selected codec.
pub trait Delivery<M: SnapshotMessage<Sender = Self::Peer>>: Sender {
    fn bind<S: Strategy>(&self, options: S::Options) -> Result<(), Self::Error>;
    fn submit(&self, value: &M) -> Result<DeliveryStatus, Self::Error>;
    fn invalidate(&self, key: u32) -> Result<bool, Self::Error>;
}
