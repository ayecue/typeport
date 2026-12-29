use duplex_client_strategy::{Delivery, Sender, SnapshotMessage};

use crate::{ClientSnapshotBinding, SnapshotLimits, SnapshotOptions, SnapshotStrategy};

pub trait SnapshotExt: Sender {
    fn register_snapshots(&self, limits: SnapshotLimits) -> Result<(), Self::Error> {
        self.register_strategy(SnapshotStrategy::new(limits))
    }

    fn bind_snapshot<M>(
        &self,
        options: SnapshotOptions,
    ) -> Result<ClientSnapshotBinding<Self, M>, Self::Error>
    where
        M: SnapshotMessage<Sender = Self::Peer>,
        Self: Delivery<M>,
    {
        let sender = self.clone();
        let session = sender.session()?;

        session.verify_snapshot::<M>()?;
        sender.bind::<SnapshotStrategy>(options)?;

        Ok(ClientSnapshotBinding::new(sender, session))
    }
}

impl<T: Sender> SnapshotExt for T {}
