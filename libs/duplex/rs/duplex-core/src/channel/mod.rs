mod close;
mod connection;
mod deferral;
mod effects;
mod exchange;
mod fragments;
mod hooks;
mod inbound;
mod io;
pub(crate) mod message;
mod options;
mod response;
mod router;
mod sender;
mod state;
mod timeouts;

use std::marker::PhantomData;
use std::rc::Rc;

pub use close::CloseFuture;
pub(crate) use connection::VersionTable;
pub use connection::{
    ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionInit, ConnectionState, Health,
    PendingConnection, VersionConflict, VersionRefusal, VersionSubject,
};
pub use exchange::{
    IncomingExchange, IncomingStream, ItemWriter, OutgoingExchange, PendingResponse, Responder,
    ResponseStream, StreamResponder, StreamWriter,
};
pub use hooks::HookId;
pub(crate) use options::ChannelSettings;
pub use options::{
    Bundle, ChannelOptions, DEFAULT_MAX_MESSAGE, DEFAULT_STREAM_WINDOW, HealthCheck,
    HealthCheckSetting, Limits, SendOptions, TransportFlavour,
};
pub use router::{HandlerAlreadyRegistered, NextMessage, NextNotification};
use state::ChannelState;
use typecast_binary::Binary;
use typecast_core::{BorrowDecode, Codec, Encode};

use crate::codec::{
    HandshakeCodec, InboundMessage, InboundNotification, OutboundMessage, PayloadCodec,
    ProtocolCodec,
};
use crate::connection_id::ConnectionId;
use crate::definition::{ErrorCode, Version};
use crate::driver::Driver;
use crate::error::Error;
use crate::migration::{CodecMigration, Migration};
use crate::protocol::{Exchange, Message, NotificationMessage, Peer, Protocol, RequestMessage};
use crate::transport::Transport;

type ResponderOf<M> = <<M as Message>::Exchange as Exchange>::Responder;
type HandleOf<M> = <<M as Message>::Exchange as Exchange>::Handle;

pub struct Channel<P: Peer, D: Driver, C: Codec = Binary>(
    Rc<Attachment<P, D>>,
    PhantomData<fn() -> C>,
);

struct Attachment<P: Peer, D: Driver> {
    transport: Transport<D>,
    channel: Rc<ChannelState<P, D>>,
}

impl<P: Peer, D: Driver, C: Codec> Channel<P, D, C> {
    #[must_use]
    pub fn new(transport: &Transport<D>, options: ChannelOptions) -> Self
    where
        P: Peer<OpenPayload = ()>,
        P::Protocol: ProtocolCodec<C>,
        (): Encode<C>,
    {
        let open_payload = C::encode_to_bytes(&(), &typecast_core::StringLayout::Utf8)
            .expect("the unit value encodes");

        Self::initialize(transport, options, open_payload)
    }

    pub fn open(
        transport: &Transport<D>,
        options: ChannelOptions,
        open_value: &P::OpenPayload,
    ) -> Result<Self, Error>
    where
        P::OpenPayload: Encode<C>,
        P::Protocol: ProtocolCodec<C>,
    {
        let open_payload = C::encode_to_bytes(open_value, <P::Protocol as Protocol>::OPEN_LAYOUT)?;

        Ok(Self::initialize(transport, options, open_payload))
    }

    fn initialize(transport: &Transport<D>, options: ChannelOptions, open_payload: Vec<u8>) -> Self
    where
        P::Protocol: ProtocolCodec<C>,
    {
        const {
            assert!(
                D::CAPABILITIES.supports(P::ROLE, <P::Protocol as Protocol>::REQUIRES),
                "the driver's transports can't carry the protocol's channels"
            );
        }

        let channel = ChannelState::attach(
            transport.state(),
            options,
            open_payload,
            HandshakeCodec::new::<C>(),
        );

        Self(
            Rc::new(Attachment {
                transport: transport.clone(),
                channel,
            }),
            PhantomData,
        )
    }

    pub fn transport(&self) -> &Transport<D> {
        &self.0.transport
    }

    pub fn driver(&self) -> &D {
        self.0.transport.driver()
    }

    #[must_use]
    pub fn state(&self) -> ConnectionState<P::Protocol> {
        self.0.channel.state()
    }

    #[must_use]
    pub fn connection(&self) -> Option<ConnectionId> {
        self.0.channel.current_connection()
    }

    #[must_use]
    pub fn version(&self) -> Option<Version> {
        self.0.channel.version()
    }

    pub fn migrate(&self, migration: impl Migration<C>) {
        self.0
            .channel
            .migrate(Rc::new(CodecMigration::new(migration)));
    }

    pub fn handle_connect(
        &self,
        handler: impl Fn(<P::Protocol as Protocol>::Open, PendingConnection<P::Protocol>) + 'static,
    ) {
        self.0.channel.handle_connect(Rc::new(handler));
    }

    pub fn subscribe_open(&self, hook: impl Fn(&ConnectionInit) + 'static) -> HookId {
        self.0.channel.hooks.subscribe_open(Rc::new(hook))
    }

    pub fn subscribe_ack(&self, hook: impl Fn(&ConnectionActive<P::Protocol>) + 'static) -> HookId {
        self.0.channel.hooks.subscribe_ack(Rc::new(hook))
    }

    pub fn subscribe_failure(
        &self,
        hook: impl Fn(&ConnectionFailure<P::Protocol>) + 'static,
    ) -> HookId {
        self.0.channel.hooks.subscribe_failure(Rc::new(hook))
    }

    pub fn subscribe_close(&self, hook: impl Fn(&ConnectionEnd) + 'static) -> HookId {
        self.0.channel.hooks.subscribe_close(Rc::new(hook))
    }

    pub fn subscribe_health(&self, hook: impl Fn(Health) + 'static) -> HookId {
        self.0.channel.hooks.subscribe_health(Rc::new(hook))
    }

    pub fn remove_hook(&self, id: HookId) {
        self.0.channel.hooks.remove(id);
    }

    #[must_use]
    pub fn health(&self) -> Health {
        self.0.channel.health()
    }

    #[must_use]
    pub fn close_reason(&self) -> Option<ErrorCode> {
        self.0.channel.close_reason()
    }

    pub fn close_event(&self) -> CloseFuture {
        self.0.channel.close_event()
    }

    pub fn close(&self, reason: ErrorCode) {
        self.0.channel.close(reason);
    }

    pub fn check(&self) {
        self.0.channel.check();
    }

    pub fn send<M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        message: &M,
    ) -> Result<HandleOf<M>, Error> {
        self.0.channel.send::<C, M>(message, SendOptions::default())
    }

    pub fn send_with<M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        message: &M,
        options: SendOptions,
    ) -> Result<HandleOf<M>, Error> {
        self.0.channel.send::<C, M>(message, options)
    }

    pub fn subscribe<N>(&self, handler: impl for<'a> Fn(N::Ref<'a>, NextNotification<N>) + 'static)
    where
        N: InboundNotification<C> + NotificationMessage<Sender = P::Remote> + 'static,
    {
        self.0.channel.handlers.subscribe::<C, N>(handler);
    }

    /// The view is valid only for this call. To retain or forward a generated view,
    /// use `message.into_owned()` and pass the result to `next.call`.
    ///
    /// # Errors
    ///
    /// Returns [`HandlerAlreadyRegistered`] if this request already has a
    /// handler. Later handlers registered with [`Self::handle`] receive owned values.
    pub fn handle_ref<M>(
        &self,
        handler: impl for<'a> Fn(M::Ref<'a>, ResponderOf<M>, NextMessage<M>) + 'static,
    ) -> Result<(), HandlerAlreadyRegistered>
    where
        M: InboundMessage<C> + RequestMessage<Sender = P::Remote> + 'static,
        for<'a> M::Ref<'a>: BorrowDecode<'a, C>,
    {
        const {
            assert!(M::Exchange::HAS_RESPONSE);
        }
        self.0.channel.handlers.handle_ref::<C, M>(handler)
    }

    pub fn handle<M>(&self, handler: impl Fn(M, ResponderOf<M>, NextMessage<M>) + 'static)
    where
        M: InboundMessage<C> + Message<Sender = P::Remote> + 'static,
    {
        const {
            assert!(
                <M::Exchange as Exchange>::HAS_RESPONSE,
                "a notification's handlers are registered with `Channel::subscribe`"
            );
        }

        self.0.channel.handlers.handle::<C, M>(handler);
    }
}

impl<P: Peer, D: Driver, C: Codec> Clone for Channel<P, D, C> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0), PhantomData)
    }
}

impl<P: Peer, D: Driver> Drop for Attachment<P, D> {
    fn drop(&mut self) {
        self.channel.close(ErrorCode::ClosedChannel);
        self.transport.state().detach(self.channel.endpoint());
    }
}
