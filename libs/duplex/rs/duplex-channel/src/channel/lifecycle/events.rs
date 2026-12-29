use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::definition::ErrorCode;
use duplex_transport::endpoint::Teardown;
use futures_channel::oneshot;

use super::close::CloseFuture;
use super::hooks::{HookId, HookRegistry};
use crate::channel::connection::{
    ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionInit, ConnectionState, Health,
};

type Listener<S> = dyn Fn(&S);

#[derive(Default)]
pub(crate) struct ChannelEmitter {
    hooks: HookRegistry,
    close_emitters: RefCell<Vec<oneshot::Sender<ErrorCode>>>,
}

impl ChannelEmitter {
    pub(crate) fn subscribe_handshake(&self, listener: Rc<Listener<ConnectionInit>>) -> HookId {
        self.hooks.subscribe_handshake(listener)
    }

    pub(crate) fn subscribe_ack(&self, listener: Rc<Listener<ConnectionActive>>) -> HookId {
        self.hooks.subscribe_ack(listener)
    }

    pub(crate) fn subscribe_failure(&self, listener: Rc<Listener<ConnectionFailure>>) -> HookId {
        self.hooks.subscribe_failure(listener)
    }

    pub(crate) fn subscribe_close(&self, listener: Rc<Listener<ConnectionEnd>>) -> HookId {
        self.hooks.subscribe_close(listener)
    }

    pub(crate) fn subscribe_health(&self, listener: Rc<dyn Fn(Health)>) -> HookId {
        self.hooks.subscribe_health(listener)
    }

    pub(crate) fn remove_hook(&self, id: HookId) {
        self.hooks.remove(id);
    }

    pub(in crate::channel) fn enter(&self, state: &ConnectionState) {
        self.hooks.enter(state);
    }

    pub(in crate::channel) fn notify_health(&self, health: Health) {
        self.hooks.notify_health(health);
    }

    pub(in crate::channel) fn close_event(&self, reason: Option<ErrorCode>) -> CloseFuture {
        if let Some(reason) = reason {
            return CloseFuture::create_ready(reason);
        }

        let (sender, receiver) = oneshot::channel();

        self.close_emitters.borrow_mut().push(sender);

        CloseFuture::from_receiver(receiver)
    }

    pub(in crate::channel) fn notify_close(&self, reason: ErrorCode, teardown: &mut Teardown) {
        for emitter in self.close_emitters.take() {
            teardown.run(|| {
                let _ = emitter.send(reason);
            });
        }
    }
}
