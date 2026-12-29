use std::marker::PhantomData;

use duplex_strategy::{DeliveryError, SendSession};

use crate::{Catalog, Peer, ProviderSide, SnapshotMessage};

/// Session metadata. Only a sender can use it to deliver on its own endpoint.
pub struct Session<P = ()>(SendSession, PhantomData<fn() -> P>);

impl<P> Copy for Session<P> {}

impl<P> Clone for Session<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Session<P> {
    pub fn new(session: SendSession) -> Self {
        Self(session, PhantomData)
    }

    pub fn target(&self) -> SendSession {
        self.0
    }

    pub fn verify(&self, current: SendSession) -> Result<(), DeliveryError> {
        if self.0 != current {
            return Err(DeliveryError::Unavailable);
        }

        Ok(())
    }
}

impl Session {
    pub fn supports<P: Peer<Side = ProviderSide>>(self, since: u16) -> bool {
        self.0.native && self.0.major == Catalog::<P>::MAJOR && since <= self.0.minor
    }
}

impl<P: Peer<Side = ProviderSide>> Session<P> {
    pub fn verify_snapshot<M: SnapshotMessage<Sender = P>>(&self) -> Result<(), DeliveryError> {
        if !Session::new(self.0).supports::<P>(M::SINCE) || !Catalog::<P>::contains::<M>() {
            return Err(DeliveryError::Unavailable);
        }

        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
