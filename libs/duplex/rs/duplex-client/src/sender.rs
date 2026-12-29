use duplex_channel::Channel;
use duplex_client_strategy::{Delivery, Sender, Session};
use duplex_core::{ClientSide, Peer, SnapshotMessage};
use duplex_strategy::{DeliveryStatus, Strategy};
use duplex_transport::{Driver, Error};
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::{Codec, ValidatedEncode};

/// Captures a verified client session for keyed delivery.
///
/// ```
/// use duplex_client::ClientSender;
/// use duplex_client_strategy_snapshot::{SnapshotExt, SnapshotOptions};
/// use duplex_test_support::Memory;
/// use duplex_test_support::fixtures::tracking_client::{Observer, Position};
/// let _ = |sender: ClientSender<Observer, Memory>, options: SnapshotOptions| {
///     sender.bind_snapshot::<Position>(options).unwrap();
/// };
/// ```
///
/// ```compile_fail,E0271
/// use duplex_client::ClientSender;
/// use duplex_client_strategy_snapshot::{SnapshotExt, SnapshotOptions};
/// use duplex_test_support::{Memory, fixtures::tracking_client::{Observer, Status}};
/// let _ = |sender: ClientSender<Observer, Memory>, options: SnapshotOptions| {
///     sender.bind_snapshot::<Status>(options).unwrap();
/// };
/// ```
///
/// ```compile_fail,E0277
/// use duplex_client::ClientSender;
/// use duplex_client_strategy_snapshot::{SnapshotExt, SnapshotOptions};
/// use duplex_test_support::{Memory, fixtures::tracking_client::{Observer, Event}};
/// let _ = |sender: ClientSender<Observer, Memory>, options: SnapshotOptions| {
///     sender.bind_snapshot::<Event>(options).unwrap();
/// };
/// ```
///
/// ```compile_fail,E0271
/// use duplex_client::ClientSender;
/// use duplex_client_strategy_snapshot::{SnapshotExt, SnapshotOptions};
/// use duplex_test_support::{Memory, fixtures::{tracking_client::Observer, tracking_provider::Position}};
/// let _ = |sender: ClientSender<Observer, Memory>, options: SnapshotOptions| {
///     sender.bind_snapshot::<Position>(options).unwrap();
/// };
/// ```
///
/// ```compile_fail,E0271
/// use duplex_client_strategy::Catalog;
/// use duplex_test_support::fixtures::tracking_client::{Observer, Location};
/// Catalog::<Observer>::contains::<Location>();
/// ```
///
/// ```compile_fail,E0271
/// use duplex_client_strategy::Session;
/// use duplex_test_support::fixtures::tracking_client::{Observer, Location};
/// let _ = |session: Session<Observer>| session.verify_snapshot::<Location>();
/// ```
///
/// ```compile_fail,E0271
/// use duplex_client::ClientChannel;
/// use duplex_test_support::{Memory, fixtures::tracking_client::Observer};
/// fn sender<C: typecast_core::Codec>(channel: &ClientChannel<Observer, Memory, C>) {
///     let _ = channel.sender();
/// }
/// ```
pub struct ClientSender<
    P: Peer<Side = ClientSide>,
    D: Driver,
    C: Codec<Writer = BinaryWriter> = Binary,
> {
    channel: Channel<P, D, C>,
    session: Session<P>,
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec<Writer = BinaryWriter>> ClientSender<P, D, C> {
    pub(crate) fn new(channel: &Channel<P, D, C>) -> Result<Self, Error> {
        Ok(Self {
            channel: channel.clone(),
            session: Session::new(channel.send_session()?),
        })
    }
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec<Writer = BinaryWriter>> Clone
    for ClientSender<P, D, C>
{
    fn clone(&self) -> Self {
        Self {
            channel: self.channel.clone(),
            session: self.session,
        }
    }
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec<Writer = BinaryWriter>> Sender
    for ClientSender<P, D, C>
{
    type Error = Error;
    type Peer = P;

    fn session(&self) -> Result<Session<P>, Error> {
        self.session.verify(self.channel.send_session()?)?;

        Ok(self.session)
    }

    fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        self.session()?;

        self.channel.register_strategy(strategy)
    }

    fn flush_delivery(&self) -> Result<(), Error> {
        let delivery = self.channel.delivery()?;

        self.session.verify(delivery.target())?;

        delivery.flush()
    }
}

impl<P, D, C, M> Delivery<M> for ClientSender<P, D, C>
where
    P: Peer<Side = ClientSide>,
    D: Driver,
    C: Codec<Writer = BinaryWriter>,
    M: SnapshotMessage<Sender = P> + ValidatedEncode<C>,
{
    fn bind<S: Strategy>(&self, options: S::Options) -> Result<(), Error> {
        let delivery = self.channel.delivery()?;

        self.session.verify(delivery.target())?;
        self.session.verify_snapshot::<M>()?;

        delivery.bind::<M, S>(options)
    }

    fn submit(&self, value: &M) -> Result<DeliveryStatus, Error> {
        let delivery = self.channel.delivery()?;

        self.session.verify(delivery.target())?;
        self.session.verify_snapshot::<M>()?;

        delivery.submit(value)
    }

    fn invalidate(&self, key: u32) -> Result<bool, Error> {
        let delivery = self.channel.delivery()?;

        self.session.verify(delivery.target())?;
        self.session.verify_snapshot::<M>()?;

        delivery.invalidate::<M>(key)
    }
}
