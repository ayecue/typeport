use std::marker::PhantomData;

use duplex_core::{ConnectionId, Peer};

use super::{ClientHost, ProviderHost};

/// The channel's side of one callback. It serves both roles; the peer type of a
/// `Transition` decides which operations a policy can call.
pub(crate) trait TransitionHost: ClientHost + ProviderHost {
    fn is_current(&self) -> bool;
    fn sender_core(&self) -> Option<u8>;
    fn connection(&self) -> Option<ConnectionId>;
}

/// Authority for one callback. Each role can only call its own operations. Stale or
/// out-of-phase operations have no effect.
///
/// A client can fail its attempt, but it can't listen:
///
/// ```
/// use duplex_channel::endpoint::{FailureDetail, Transition};
/// use duplex_core::{ClientSide, ErrorCode, Peer};
///
/// fn fail<P: Peer<Side = ClientSide>>(transition: &Transition<'_, P>) {
///     transition.fail(ErrorCode::Timeout, FailureDetail::default());
/// }
/// ```
///
/// ```compile_fail,E0599
/// use duplex_channel::endpoint::Transition;
/// use duplex_core::{ClientSide, Peer};
///
/// fn listen<P: Peer<Side = ClientSide>>(transition: &Transition<'_, P>) {
///     transition.listen();
/// }
/// ```
///
/// A provider can listen, but it can't fail its channel:
///
/// ```
/// use duplex_channel::endpoint::Transition;
/// use duplex_core::{Peer, ProviderSide};
///
/// fn listen<P: Peer<Side = ProviderSide>>(transition: &Transition<'_, P>) {
///     transition.listen();
/// }
/// ```
///
/// ```compile_fail,E0599
/// use duplex_channel::endpoint::{FailureDetail, Transition};
/// use duplex_core::{ErrorCode, Peer, ProviderSide};
///
/// fn fail<P: Peer<Side = ProviderSide>>(transition: &Transition<'_, P>) {
///     transition.fail(ErrorCode::Timeout, FailureDetail::default());
/// }
/// ```
pub struct Transition<'a, P: Peer> {
    pub(super) host: &'a dyn TransitionHost,
    peer: PhantomData<fn() -> P>,
}

impl<'a, P: Peer> Transition<'a, P> {
    pub(crate) fn new(host: &'a dyn TransitionHost) -> Self {
        Self {
            host,
            peer: PhantomData,
        }
    }

    /// Whether the attempt is unchanged and this callback has not performed an operation yet.
    pub fn is_current(&self) -> bool {
        self.host.is_current()
    }

    /// From the batch header of the input. `None` if the callback has no input.
    pub fn sender_core(&self) -> Option<u8> {
        self.host.sender_core()
    }

    /// The connection of the active session.
    pub fn connection(&self) -> Option<ConnectionId> {
        self.host.connection()
    }
}
