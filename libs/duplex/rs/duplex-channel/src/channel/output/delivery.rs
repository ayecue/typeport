use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer, SnapshotMessage};
use duplex_strategy::Strategy;
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::frame::FrameEncoder;
use duplex_transport::{DeliveryStatus, Driver, Error};
use typecast_binary::BinaryWriter;
use typecast_core::{Codec, ValidatedEncode};
use typedef_core::Validation;

use crate::channel::options::ChannelSettings;
use crate::channel::output::FrameOutput;
use crate::channel::session::Session;
use crate::codec::ErrorMapper;

pub(in crate::channel) struct DeliveryBinding<'a, P: Peer, D: Driver> {
    transport: &'a EndpointTransport<D>,
    settings: &'a ChannelSettings,
    target: Result<Option<(ConnectionId, Session)>, Error>,
    connection: Option<ConnectionId>,
    _peer: std::marker::PhantomData<fn() -> P>,
}

impl<'a, P: Peer, D: Driver> DeliveryBinding<'a, P, D> {
    pub(in crate::channel) fn new(
        transport: &'a EndpointTransport<D>,
        settings: &'a ChannelSettings,
        target: Result<Option<(ConnectionId, Session)>, Error>,
        connection: Option<ConnectionId>,
    ) -> Self {
        Self {
            transport,
            settings,
            target,
            connection,
            _peer: std::marker::PhantomData,
        }
    }

    pub(in crate::channel) fn bind<C, M, S: Strategy>(
        self,
        options: S::Options,
    ) -> Result<(), Error>
    where
        C: Codec<Writer = BinaryWriter>,
        M: SnapshotMessage<Sender = P> + ValidatedEncode<C>,
    {
        let (connection, _) = self.target?.ok_or(Error::Unavailable)?;

        self.transport
            .bind_delivery::<S>(connection, M::ID, self.settings.bundle, options)
    }

    pub(in crate::channel) fn submit<C, M>(
        self,
        message: &M,
        verify: impl Fn() -> Result<(), Error>,
    ) -> Result<DeliveryStatus, Error>
    where
        C: Codec<Writer = BinaryWriter>,
        M: SnapshotMessage<Sender = P> + ValidatedEncode<C>,
    {
        let (connection, session) = self.target?.ok_or(Error::Unavailable)?;
        let (binding, limit) = self.transport.delivery_binding(connection, M::ID)?;

        message
            .validate(&Validation::Any)
            .map_err(ErrorMapper::map_validation)?;
        verify()?;

        let bytes = BinaryWriter::encode_bounded(limit.min(self.settings.max_message), |writer| {
            let mut frames = FrameEncoder::new(writer, session.minor());

            frames.set_limit(FrameOutput::<P, D>::limit_of(
                self.settings,
                M::REQUIREMENTS,
            ));

            frames.write_message(M::ID, None, |body| {
                message.encode(body).map_err(ErrorMapper::map_codec)
            })
        })?
        .ok_or(Error::Rejection(ErrorCode::Overload))?;

        let key = message.snapshot_key();

        verify()?;

        self.transport
            .submit(connection, M::ID, binding, key, bytes)
    }

    pub(in crate::channel) fn invalidate<M: SnapshotMessage<Sender = P>>(self, key: u32) -> bool {
        self.connection
            .is_some_and(|connection| self.transport.invalidate(connection, M::ID, key))
    }

    pub(in crate::channel) fn flush(self) {
        if let Some(connection) = self.connection {
            self.transport.flush_delivery(connection);
        }
    }
}
