use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::definition::{ErrorCode, Version};
use duplex_core::{ConnectionId, Peer};
use duplex_strategy::Strategy;
use duplex_transport::{Driver, Error};
use typecast_binary::Binary;
use typecast_core::Codec;

use crate::channel::{
    Attachment, CloseFuture, ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionInit,
    ConnectionState, Health, HookId, observation,
};

pub struct Channel<P: Peer, D: Driver, C: Codec = Binary>(
    pub(crate) Rc<Attachment<P, D>>,
    pub(crate) PhantomData<fn() -> C>,
);

impl<P: Peer, D: Driver, C: Codec> observation::ObservedChannel for Channel<P, D, C> {
    fn observation(&self) -> Option<duplex_transport::Observation<observation::ChannelOccupancy>> {
        self.0.endpoint().observation()
    }
}

impl<P: Peer, D: Driver, C: Codec> Channel<P, D, C> {
    /// Waits for local completion across all channels sharing the transport.
    pub async fn drain(&self) -> Result<(), Error> {
        self.0.access().drain().await
    }

    /// Bytes queued by the shared driver, excluding pending channel output.
    #[must_use]
    pub fn queued_bytes(&self) -> usize {
        self.0.access().queued_bytes()
    }

    /// The strategy is shared by all channels on the transport.
    pub fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        self.0.access().register_strategy(strategy)
    }

    #[must_use]
    pub fn state(&self) -> ConnectionState {
        self.0.endpoint().state()
    }

    #[must_use]
    pub fn connection(&self) -> Option<ConnectionId> {
        self.0.endpoint().current_connection()
    }

    #[must_use]
    pub fn version(&self) -> Option<Version> {
        self.0.endpoint().version()
    }

    pub fn subscribe_handshake(&self, hook: impl Fn(&ConnectionInit) + 'static) -> HookId {
        self.0
            .endpoint()
            .events()
            .subscribe_handshake(Rc::new(hook))
    }

    pub fn subscribe_ack(&self, hook: impl Fn(&ConnectionActive) + 'static) -> HookId {
        self.0.endpoint().events().subscribe_ack(Rc::new(hook))
    }

    pub fn subscribe_failure(&self, hook: impl Fn(&ConnectionFailure) + 'static) -> HookId
    where
        P: Peer<Side = duplex_core::ClientSide>,
    {
        self.0.endpoint().events().subscribe_failure(Rc::new(hook))
    }

    pub fn subscribe_close(&self, hook: impl Fn(&ConnectionEnd) + 'static) -> HookId {
        self.0.endpoint().events().subscribe_close(Rc::new(hook))
    }

    pub fn subscribe_health(&self, hook: impl Fn(Health) + 'static) -> HookId {
        self.0.endpoint().events().subscribe_health(Rc::new(hook))
    }

    pub fn remove_hook(&self, id: HookId) {
        self.0.endpoint().events().remove_hook(id);
    }

    #[must_use]
    pub fn health(&self) -> Health {
        self.0.endpoint().health()
    }

    #[must_use]
    pub fn close_reason(&self) -> Option<ErrorCode> {
        self.0.endpoint().close_reason()
    }

    pub fn close_event(&self) -> CloseFuture {
        self.0.endpoint().close_event()
    }

    pub fn close(&self, reason: ErrorCode) {
        self.0.endpoint().close(reason);
    }

    pub fn check(&self) {
        self.0.endpoint().check();
    }
}

impl<P: Peer, D: Driver, C: Codec> Clone for Channel<P, D, C> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0), PhantomData)
    }
}
