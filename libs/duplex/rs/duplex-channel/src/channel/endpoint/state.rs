use std::cell::Cell;
use std::rc::{Rc, Weak};

use duplex_core::definition::{ErrorCode, Version};
use duplex_core::{ConnectionId, Peer};
use duplex_transport::Driver;
use duplex_transport::endpoint::WeakEndpoint;

use crate::channel::connection::{ConnectionState, Health};
use crate::channel::dispatch::DeadlineTimer;
use crate::channel::input::SessionInput;
use crate::channel::lifecycle::{ChannelEmitter, CloseFuture, SessionLifecycle};
use crate::channel::options::ChannelSettings;
use crate::channel::output::ChannelOutput;
use crate::channel::router::HandlerTable;
use crate::endpoint::EndpointPolicy;
use crate::exchange::ExchangeStore;

pub(in crate::channel) struct ChannelEndpoint<P: Peer, D: Driver> {
    pub(super) this: Weak<Self>,
    pub(super) transport: Rc<WeakEndpoint<D>>,
    pub(super) settings: ChannelSettings,
    pub(super) lifecycle: SessionLifecycle<D>,
    pub(super) events: ChannelEmitter,
    pub(super) store: ExchangeStore,
    pub(super) handlers: HandlerTable<P>,
    pub(super) input: SessionInput,
    pub(super) deadlines: DeadlineTimer<D>,
    pub(super) output: ChannelOutput,
    pub(super) policy: Box<dyn EndpointPolicy<P>>,
    pub(super) eligible: bool,
    pub(super) initial_id: u32,
    pub(super) started: Cell<bool>,
}

impl<P: Peer, D: Driver> ChannelEndpoint<P, D> {
    pub(in crate::channel) fn events(&self) -> &ChannelEmitter {
        &self.events
    }

    pub(in crate::channel) fn handlers(&self) -> &HandlerTable<P> {
        &self.handlers
    }

    pub(in crate::channel) fn state(&self) -> ConnectionState {
        self.lifecycle.state()
    }

    pub(in crate::channel) fn current_connection(&self) -> Option<ConnectionId> {
        self.lifecycle.current_connection()
    }

    pub(in crate::channel) fn version(&self) -> Option<Version> {
        self.lifecycle.version()
    }

    pub(in crate::channel) fn health(&self) -> Health {
        self.lifecycle.health()
    }

    pub(in crate::channel) fn close_reason(&self) -> Option<ErrorCode> {
        self.lifecycle.close_reason()
    }

    pub(in crate::channel) fn close_event(&self) -> CloseFuture {
        self.events.close_event(self.close_reason())
    }
}
