use std::marker::PhantomData;

use duplex_core::{ClientSide, Message, Peer, Protocol};

/// The generated peer table is indexed by the outgoing message ID.
pub struct Catalog<P: Peer<Side = ClientSide>>(PhantomData<fn() -> P>);

impl<P: Peer<Side = ClientSide>> Catalog<P> {
    pub const MAJOR: u16 = P::Protocol::VERSION.major;

    pub fn contains<M: Message<Sender = P>>() -> bool {
        P::SEND_REQUIREMENTS
            .get(M::ID as usize)
            .is_some_and(|requirements| requirements.limit == M::REQUIREMENTS.limit)
    }

    pub fn body_limit<M: Message<Sender = P>>(validates: bool) -> usize {
        Self::resolve_limit(validates, M::REQUIREMENTS.limit as usize)
    }

    pub fn resolve_limit(validates: bool, declared_limit: usize) -> usize {
        if validates {
            declared_limit
        } else {
            usize::MAX
        }
    }
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
