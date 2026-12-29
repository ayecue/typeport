use duplex_core::{Peer, Protocol, SnapshotMessage};
use duplex_strategy::{DeliveryStatus, SendSession, Strategy};
use duplex_transport::{Driver, Error};
use typecast_binary::BinaryWriter;
use typecast_core::{Codec, ValidatedEncode};

use super::Channel;
use super::output::DeliveryBinding;

pub struct DeliverySender<'a, P: Peer, D: Driver, C: Codec> {
    channel: &'a Channel<P, D, C>,
    target: SendSession,
}

impl<'a, P: Peer, D: Driver, C: Codec<Writer = BinaryWriter>> DeliverySender<'a, P, D, C> {
    pub(super) fn new(channel: &'a Channel<P, D, C>) -> Result<Self, Error> {
        Ok(Self {
            channel,
            target: channel.send_session()?,
        })
    }

    pub fn target(&self) -> SendSession {
        self.target
    }

    fn verify(&self) -> Result<(), Error> {
        if self.channel.send_session()? != self.target {
            return Err(Error::Unavailable);
        }

        Ok(())
    }

    fn binding<M: SnapshotMessage<Sender = P>>(&self) -> Result<DeliveryBinding<'_, P, D>, Error> {
        self.verify()?;
        if !self.target.native
            || self.target.major != P::Protocol::VERSION.major
            || M::SINCE > self.target.minor
            || P::SEND_REQUIREMENTS
                .get(M::ID as usize)
                .is_none_or(|requirements| requirements.limit != M::REQUIREMENTS.limit)
        {
            return Err(Error::Unavailable);
        }

        Ok(self.channel.0.endpoint().delivery(self.channel.0.access()))
    }

    pub fn bind<M, S: Strategy>(&self, options: S::Options) -> Result<(), Error>
    where
        M: SnapshotMessage<Sender = P> + ValidatedEncode<C>,
    {
        self.binding::<M>()?
            .bind::<C, M, S>(options)
            .inspect_err(|error| self.channel.0.endpoint().record_error(error))
    }

    pub fn submit<M>(&self, message: &M) -> Result<DeliveryStatus, Error>
    where
        M: SnapshotMessage<Sender = P> + ValidatedEncode<C>,
    {
        self.binding::<M>()?
            .submit::<C, M>(message, || self.verify())
            .inspect_err(|error| self.channel.0.endpoint().record_error(error))
    }

    pub fn invalidate<M: SnapshotMessage<Sender = P>>(&self, key: u32) -> Result<bool, Error> {
        Ok(self.binding::<M>()?.invalidate::<M>(key))
    }

    pub fn flush(&self) -> Result<(), Error> {
        self.verify()?;
        self.channel
            .0
            .endpoint()
            .delivery(self.channel.0.access())
            .flush();

        Ok(())
    }
}
