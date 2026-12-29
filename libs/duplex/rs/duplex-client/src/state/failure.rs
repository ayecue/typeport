use std::marker::PhantomData;

use duplex_channel::ConnectionFailure;
use duplex_core::{ErrorCode, Protocol};

use crate::failure::{RefusalDetail, VersionRefusal};

pub struct ClientFailure<Pr: Protocol> {
    failure: ConnectionFailure,
    protocol: PhantomData<fn() -> Pr>,
}

impl<Pr: Protocol> Clone for ClientFailure<Pr> {
    fn clone(&self) -> Self {
        Self::new(self.failure.clone())
    }
}

impl<Pr: Protocol> ClientFailure<Pr> {
    pub(crate) fn new(failure: ConnectionFailure) -> Self {
        Self {
            failure,
            protocol: PhantomData,
        }
    }

    pub(crate) fn adapt_hook(hook: impl Fn(&Self) + 'static) -> impl Fn(&ConnectionFailure) {
        move |failure| hook(&Self::new(failure.clone()))
    }

    #[must_use]
    pub fn reason(&self) -> ErrorCode {
        self.failure.reason()
    }

    #[must_use]
    pub fn refusal(&self) -> Option<&Pr::Refusal> {
        self.detail()?.refusal.as_ref()
    }

    #[must_use]
    pub fn version_refusal(&self) -> Option<&VersionRefusal> {
        self.detail()?.version.as_ref()
    }

    fn detail(&self) -> Option<&RefusalDetail<Pr>> {
        self.failure.detail()
    }
}
