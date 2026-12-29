use std::rc::Rc;

use duplex_transport::endpoint::Teardown;

use super::table::HookTable;
use super::{Hook, HookId};
use crate::channel::connection::{
    ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionInit, ConnectionState, Health,
};
use crate::keys::HookKey;

type Listener<S> = dyn Fn(&S);

#[derive(Default)]
pub(in crate::channel) struct HookRegistry {
    handshake: HookTable<Listener<ConnectionInit>>,
    ack: HookTable<Listener<ConnectionActive>>,
    failure: HookTable<Listener<ConnectionFailure>>,
    close: HookTable<Listener<ConnectionEnd>>,
    health: HookTable<dyn Fn(Health)>,
}

impl HookRegistry {
    pub(in crate::channel) fn subscribe_handshake(
        &self,
        listener: Rc<Listener<ConnectionInit>>,
    ) -> HookId {
        Self::create_id(Hook::Handshake, self.handshake.add(listener))
    }

    pub(in crate::channel) fn subscribe_ack(
        &self,
        listener: Rc<Listener<ConnectionActive>>,
    ) -> HookId {
        Self::create_id(Hook::Ack, self.ack.add(listener))
    }

    pub(in crate::channel) fn subscribe_failure(
        &self,
        listener: Rc<Listener<ConnectionFailure>>,
    ) -> HookId {
        Self::create_id(Hook::Failure, self.failure.add(listener))
    }

    pub(in crate::channel) fn subscribe_close(
        &self,
        listener: Rc<Listener<ConnectionEnd>>,
    ) -> HookId {
        Self::create_id(Hook::Close, self.close.add(listener))
    }

    pub(in crate::channel) fn subscribe_health(&self, listener: Rc<dyn Fn(Health)>) -> HookId {
        Self::create_id(Hook::Health, self.health.add(listener))
    }

    pub(in crate::channel) fn remove(&self, id: HookId) {
        match id.hook() {
            Hook::Handshake => self.handshake.remove(id.handle()),
            Hook::Ack => self.ack.remove(id.handle()),
            Hook::Failure => self.failure.remove(id.handle()),
            Hook::Close => self.close.remove(id.handle()),
            Hook::Health => self.health.remove(id.handle()),
        }
    }

    pub(in crate::channel) fn enter(&self, state: &ConnectionState) {
        match state {
            ConnectionState::Init(init) => {
                self.handshake.snapshot().iter().for_each(|hook| hook(init));
            }
            ConnectionState::Active(active) => {
                self.ack.snapshot().iter().for_each(|hook| hook(active));
            }
            ConnectionState::Failure(failure) => {
                self.failure
                    .snapshot()
                    .iter()
                    .for_each(|hook| hook(failure));
            }
            ConnectionState::End(final_state) => {
                let mut teardown = Teardown::default();

                for hook in self.close.snapshot() {
                    teardown.run(|| hook(final_state));
                    teardown.run(|| drop(hook));
                }

                teardown.finish();
            }
        }
    }

    pub(in crate::channel) fn notify_health(&self, health: Health) {
        for hook in self.health.snapshot() {
            hook(health);
        }
    }

    fn create_id(hook: Hook, handle: HookKey) -> HookId {
        HookId::new(hook, handle)
    }
}
