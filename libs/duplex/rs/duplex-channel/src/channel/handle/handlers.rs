use duplex_core::{ExchangeShape, Message, NotificationMessage, Peer, RequestMessage};
use duplex_transport::Driver;
use typecast_core::{BorrowDecode, Codec};

use super::Channel;
use crate::binding::{InboundMessage, InboundNotification, ResponderOf};
use crate::channel::{HandlerAlreadyRegistered, NextMessage, NextNotification};

impl<P: Peer, D: Driver, C: Codec> Channel<P, D, C> {
    pub fn subscribe<N>(&self, handler: impl for<'a> Fn(N::Ref<'a>, NextNotification<N>) + 'static)
    where
        N: InboundNotification<C> + NotificationMessage<Sender = P::Remote> + 'static,
    {
        self.0.endpoint().handlers().subscribe::<C, N>(handler);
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

        self.0.endpoint().handlers().handle_ref::<C, M>(handler)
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

        self.0.endpoint().handlers().handle::<C, M>(handler);
    }
}
