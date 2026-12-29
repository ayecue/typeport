use duplex_channel::endpoint::{Registration, ValidationSettings};
use duplex_channel::{
    ChannelOptions, ConnectionEnd, ConnectionInit, HandlerAlreadyRegistered, Health, HookId,
    InboundMessage, InboundNotification, NextMessage, NextNotification, ResponderOf, WeakChannel,
};
use duplex_core::{ClientSide, Message, NotificationMessage, Peer, Protocol, RequestMessage};
use duplex_transport::{Driver, Transport};
use typecast_binary::Binary;
use typecast_core::{BorrowDecode, Codec};

use crate::handshake::{HandshakeCodec, InitRequest};
use crate::{ClientActive, ClientChannel, ClientCodec, ClientFailure, ConnectError};

/// Collects handlers and startup hooks without reserving the endpoint.
pub struct Client<P: Peer<Side = ClientSide>, D: Driver, C: Codec = Binary> {
    registration: Registration<P, D, C>,
    validation: ValidationSettings,
}

impl<P: Peer<Side = ClientSide>, D: Driver, C: Codec> Client<P, D, C> {
    /// A client checks what it sends and trusts the provider's values.
    pub fn new(transport: &Transport<D>, options: ChannelOptions) -> Self {
        let validates = !options.skip_validation;

        Self {
            registration: Registration::new(transport, options)
                .with_batch_policy(duplex_client_strategy_batch::Policy::describe::<P>),
            validation: ValidationSettings {
                input: false,
                output: validates,
                output_limit: validates,
            },
        }
    }

    /// A reference that handlers can retain. It resolves once the channel is attached.
    pub fn weak_channel(&self) -> WeakChannel<P, D, C> {
        self.registration.weak_channel()
    }

    pub fn subscribe_handshake(&self, hook: impl Fn(&ConnectionInit) + 'static) -> HookId {
        self.registration.subscribe_handshake(hook)
    }

    pub fn subscribe_ack(&self, hook: impl Fn(&ClientActive<P::Protocol>) + 'static) -> HookId {
        self.registration
            .subscribe_ack(ClientActive::adapt_hook(hook))
    }

    pub fn subscribe_failure(
        &self,
        hook: impl Fn(&ClientFailure<P::Protocol>) + 'static,
    ) -> HookId {
        self.registration
            .subscribe_failure(ClientFailure::adapt_hook(hook))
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

    /// Opens a protocol with a unit request, including Ack-only handshakes.
    pub fn connect(self) -> Result<ClientChannel<P, D, C>, ConnectError>
    where
        P::Protocol: ClientCodec<C> + Protocol<Open = ()>,
    {
        self.open(&())
    }

    /// Encodes the request before installation. Success indicates attachment only.
    pub fn open(
        self,
        value: &<P::Protocol as Protocol>::Open,
    ) -> Result<ClientChannel<P, D, C>, ConnectError>
    where
        P::Protocol: ClientCodec<C>,
    {
        let payload = <P::Protocol as ClientCodec<C>>::encode_open(value)
            .map_err(ConnectError::OpenPayload)?;
        let [.., a, b, c, d] = self.registration.random_bytes();
        let request = InitRequest::new(
            u32::from_le_bytes([a, b, c, d]),
            payload,
            HandshakeCodec::new::<C>(),
        );

        Ok(self.registration.attach(request, self.validation)?.into())
    }
}
