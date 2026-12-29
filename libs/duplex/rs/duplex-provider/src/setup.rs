use std::rc::Rc;

use duplex_channel::endpoint::{Registration, ValidationSettings};
use duplex_channel::{
    ChannelOptions, ConnectionActive, ConnectionEnd, ConnectionInit, HandlerAlreadyRegistered,
    Health, HookId, InboundMessage, InboundNotification, NextMessage, NextNotification,
    ResponderOf, WeakChannel,
};
use duplex_core::{Message, NotificationMessage, Peer, Protocol, ProviderSide, RequestMessage};
use duplex_transport::{Driver, Transport};
use typecast_binary::Binary;
use typecast_core::{BorrowDecode, Codec};

use crate::handshake::HandshakeCodec;
use crate::listener::{ConnectCallback, Listener};
use crate::migration::{CodecMigration, MigrationTable, PerConnectionStepFactory};
use crate::{
    DeclaredHandshake, ListenError, Migration, MigrationContext, PendingConnection,
    ProviderChannel, ProviderCodec, ProviderProtocol,
};

/// Collects handlers and startup hooks without reserving the endpoint.
pub struct Provider<P: Peer<Side = ProviderSide>, D: Driver, C: Codec = Binary> {
    registration: Registration<P, D, C>,
    validation: ValidationSettings,
    migrations: MigrationTable,
    handler: Option<ConnectCallback<P::Protocol>>,
}

impl<P: Peer<Side = ProviderSide>, D: Driver, C: Codec> Provider<P, D, C> {
    /// A provider always checks what it receives, even if the options skip the checks of
    /// what it sends.
    pub fn new(transport: &Transport<D>, options: ChannelOptions) -> Self {
        let validation = ValidationSettings {
            input: true,
            output: !options.skip_validation,
            output_limit: false,
        };

        Self {
            registration: Registration::new(transport, options)
                .with_batch_policy(duplex_provider_strategy_batch::Policy::describe::<P>),
            validation,
            migrations: MigrationTable::default(),
            handler: None,
        }
    }

    /// A reference that handlers can retain. It resolves once the channel is attached.
    pub fn weak_channel(&self) -> WeakChannel<P, D, C> {
        self.registration.weak_channel()
    }

    pub fn subscribe_handshake(&self, hook: impl Fn(&ConnectionInit) + 'static) -> HookId {
        self.registration.subscribe_handshake(hook)
    }

    pub fn subscribe_ack(&self, hook: impl Fn(&ConnectionActive) + 'static) -> HookId {
        self.registration.subscribe_ack(hook)
    }

    pub fn subscribe_close(&self, hook: impl Fn(&ConnectionEnd) + 'static) -> HookId {
        self.registration.subscribe_close(hook)
    }

    pub fn subscribe_health(&self, hook: impl Fn(Health) + 'static) -> HookId {
        self.registration.subscribe_health(hook)
    }

    pub fn remove_hook(&self, id: HookId) {
        self.registration.remove_hook(id);
    }

    pub fn subscribe<N>(&self, handler: impl for<'a> Fn(N::Ref<'a>, NextNotification<N>) + 'static)
    where
        N: InboundNotification<C> + NotificationMessage<Sender = P::Remote> + 'static,
    {
        self.registration.subscribe::<N>(handler);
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
        self.registration.handle_ref::<M>(handler)
    }

    pub fn handle<M>(&self, handler: impl Fn(M, ResponderOf<M>, NextMessage<M>) + 'static)
    where
        M: InboundMessage<C> + Message<Sender = P::Remote> + 'static,
    {
        self.registration.handle::<M>(handler);
    }

    /// Replaces the previous connection handler. Dropping its decision refuses the request.
    pub fn handle_connect(
        &mut self,
        handler: impl Fn(<P::Protocol as Protocol>::Open, PendingConnection<P::Protocol>) + 'static,
    ) where
        P::Protocol: DeclaredHandshake,
    {
        self.handler = Some(Rc::new(handler));
    }

    /// Adds one conversion step (adjacent or direct multi-major jump). Order is unrestricted;
    /// every registered major must reach this peer.
    pub fn migrate(&mut self, step: impl Migration<C>) {
        self.migrations.add(Rc::new(CodecMigration::new(step)));
    }

    /// Adds a per-connection migration factory, instantiated once per incoming older-major connection.
    pub fn migrate_per_connection<M: Migration<C>>(
        &mut self,
        factory: impl Fn(&MigrationContext) -> M + 'static,
    ) {
        self.migrations
            .add_factory(Rc::new(PerConnectionStepFactory::<_, M, C>::new(factory)));
    }

    /// Validates the migration chain and installs the listener. Peer acceptance is asynchronous.
    pub fn listen(mut self) -> Result<ProviderChannel<P, D, C>, ListenError>
    where
        P::Protocol: ProviderCodec<C>,
    {
        self.migrations.validate::<P>()?;
        if P::Protocol::HANDSHAKE == P::Protocol::AUTOMATIC_ACK.is_some()
            || (!P::Protocol::HANDSHAKE && self.handler.is_some())
        {
            return Err(ListenError::InvalidHandshake);
        }

        let listener = Listener::new(self.migrations, self.handler, HandshakeCodec::new::<C>());

        Ok(self.registration.attach(listener, self.validation)?.into())
    }
}
