use std::marker::PhantomData;

use duplex_provider_strategy::{Delivery, Sender, Session, SnapshotMessage};
use duplex_strategy::DeliveryStatus;

pub struct ProviderSnapshotBinding<T: Sender, M> {
    session: Session<T::Peer>,
    sender: T,
    message: PhantomData<fn(&M)>,
}

impl<T, M> ProviderSnapshotBinding<T, M>
where
    T: Delivery<M>,
    M: SnapshotMessage<Sender = T::Peer>,
{
    pub(crate) fn new(sender: T, session: Session<T::Peer>) -> Self {
        Self {
            session,
            sender,
            message: PhantomData,
        }
    }

    fn verify(&self) -> Result<(), T::Error> {
        self.session.verify(self.sender.session()?.target())?;

        Ok(())
    }

    pub fn submit(&self, message: &M) -> Result<DeliveryStatus, T::Error> {
        self.verify()?;

        self.sender.submit(message)
    }

    pub fn invalidate(&self, key: u32) -> Result<bool, T::Error> {
        self.verify()?;

        self.sender.invalidate(key)
    }

    /// Marks all bindings on this channel eligible for selection.
    pub fn flush(&self) -> Result<(), T::Error> {
        self.verify()?;

        self.sender.flush_delivery()
    }
}
