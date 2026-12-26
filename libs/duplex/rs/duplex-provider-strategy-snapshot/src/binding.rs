use duplex_provider_strategy::{Delivery, Sender, SnapshotMessage};

use crate::{Offers, SnapshotLimits, SnapshotOptions, Snapshots};

pub trait SnapshotExt: Sender {
    fn register_snapshots(&self, limits: SnapshotLimits) -> Result<(), Self::Error> {
        self.register_strategy(Snapshots::new(limits))
    }

    fn bind_snapshot<M>(&self, options: SnapshotOptions) -> Result<Offers<Self, M>, Self::Error>
    where
        M: SnapshotMessage<Sender = Self::Peer>,
        Self: Delivery<M>,
    {
        let sender = self.clone();
        let session = sender.session()?;

        session.verify_snapshot::<M>()?;
        sender.bind::<Snapshots>(options)?;

        Ok(Offers::new(sender, session))
    }
}

impl<T: Sender> SnapshotExt for T {}
