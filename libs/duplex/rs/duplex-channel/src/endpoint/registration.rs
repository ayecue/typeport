use std::cell::OnceCell;
use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::{ExchangeShape, Message, NotificationMessage, Peer, RequestMessage};
use duplex_transport::{Driver, Transport};
use typecast_core::{BorrowDecode, Codec};

use super::{AttachError, EndpointPolicy, ValidationSettings, WeakChannel};
use crate::binding::ResponderOf;
use crate::channel::{Attachment, ChannelEmitter, HandlerTable};
use crate::{
    Channel, ChannelOptions, ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionInit,
    HandlerAlreadyRegistered, Health, HookId, InboundMessage, InboundNotification, NextMessage,
    NextNotification,
};

/// Configuration owned until insertion. No endpoint is reserved by an unused builder.
pub struct Registration<P: Peer, D: Driver, C: Codec> {
    transport: Transport<D>,
    options: ChannelOptions,
    batch: Option<duplex_strategy::BatchPolicy>,
    events: ChannelEmitter,
    handlers: HandlerTable<P>,
    link: OnceCell<WeakChannel<P, D, C>>,
}

impl<P: Peer, D: Driver, C: Codec> Registration<P, D, C> {
    pub fn new(transport: &Transport<D>, options: ChannelOptions) -> Self {
        Self {
            transport: transport.clone(),
            options,
            batch: None,
            events: ChannelEmitter::default(),
            handlers: HandlerTable::default(),
            link: OnceCell::new(),
        }
    }

    #[must_use]
    pub fn with_batch_policy(mut self, policy: duplex_strategy::BatchPolicy) -> Self {
        self.batch = Some(policy);

        self
    }

    pub fn weak_channel(&self) -> WeakChannel<P, D, C> {
        self.link.get_or_init(WeakChannel::new).clone()
    }

    pub fn random_bytes(&self) -> [u8; 16] {
        self.transport.driver().random_bytes()
    }

    pub fn attach(
        self,
        policy: impl EndpointPolicy<P>,
        validation: ValidationSettings,
    ) -> Result<Channel<P, D, C>, AttachError> {
        let attachment = Attachment::attach(
            &self.transport,
            self.options,
            self.batch,
            validation,
            Box::new(policy),
            self.events,
            self.handlers,
        )?;

        if let Some(link) = self.link.get() {
            link.bind(&attachment);
        }

        attachment.schedule_start();

        Ok(Channel(attachment, PhantomData))
    }

    pub fn subscribe_handshake(&self, hook: impl Fn(&ConnectionInit) + 'static) -> HookId {
        self.events.subscribe_handshake(Rc::new(hook))
    }

    pub fn subscribe_ack(&self, hook: impl Fn(&ConnectionActive) + 'static) -> HookId {
        self.events.subscribe_ack(Rc::new(hook))
    }

    pub fn subscribe_failure(&self, hook: impl Fn(&ConnectionFailure) + 'static) -> HookId
    where
        P: Peer<Side = duplex_core::ClientSide>,
    {
        self.events.subscribe_failure(Rc::new(hook))
    }

    pub fn subscribe_close(&self, hook: impl Fn(&ConnectionEnd) + 'static) -> HookId {
        self.events.subscribe_close(Rc::new(hook))
    }

    pub fn subscribe_health(&self, hook: impl Fn(Health) + 'static) -> HookId {
        self.events.subscribe_health(Rc::new(hook))
    }

    pub fn remove_hook(&self, id: HookId) {
        self.events.remove_hook(id);
    }

    pub fn subscribe<N>(&self, handler: impl for<'a> Fn(N::Ref<'a>, NextNotification<N>) + 'static)
    where
        N: InboundNotification<C> + NotificationMessage<Sender = P::Remote> + 'static,
    {
        self.handlers.subscribe::<C, N>(handler);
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

        self.handlers.handle_ref::<C, M>(handler)
    }

    pub fn handle<M>(&self, handler: impl Fn(M, ResponderOf<M>, NextMessage<M>) + 'static)
    where
        M: InboundMessage<C> + Message<Sender = P::Remote> + 'static,
    {
        const {
            assert!(
                <M::Exchange as ExchangeShape>::HAS_RESPONSE,
                "a notification's handlers are registered with `Channel::subscribe`"
            );
        }

        self.handlers.handle::<C, M>(handler);
    }
}
