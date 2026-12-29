use std::marker::PhantomData;

use duplex_channel::ConnectionActive;
use duplex_core::{ConnectionId, Protocol, Version};

pub struct ClientActive<Pr: Protocol> {
    active: ConnectionActive,
    protocol: PhantomData<fn() -> Pr>,
}

impl<Pr: Protocol> Clone for ClientActive<Pr> {
    fn clone(&self) -> Self {
        Self::new(self.active.clone())
    }
}

impl<Pr: Protocol> ClientActive<Pr> {
    pub(crate) fn new(active: ConnectionActive) -> Self {
        Self {
            active,
            protocol: PhantomData,
        }
    }

    pub(crate) fn adapt_hook(hook: impl Fn(&Self) + 'static) -> impl Fn(&ConnectionActive) {
        move |active| hook(&Self::new(active.clone()))
    }

    #[must_use]
    pub fn id(&self) -> ConnectionId {
        self.active.id()
    }

    #[must_use]
    pub fn version(&self) -> Version {
        self.active.version()
    }

    #[must_use]
    pub fn ack(&self) -> Option<&Pr::Ack> {
        self.active.detail()
    }

    #[must_use]
    pub fn deprecation(&self) -> Option<(Version, &str)> {
        self.active.deprecation()
    }
}
