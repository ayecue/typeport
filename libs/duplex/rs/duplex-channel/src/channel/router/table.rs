use std::cell::RefCell;

use duplex_core::{Message, NotificationMessage, Peer, RequestMessage};
use typecast_core::{BorrowDecode, Codec};

use super::{
    HandlerAlreadyRegistered, MessageHandler, MessageHandlerMeta, NextMessage, NextNotification,
    NotificationCallback, NotificationHandler, RequestCallback,
};
use crate::binding::{InboundMessage, InboundNotification, ResponderOf};

pub(crate) struct HandlerTable<P: Peer> {
    notifications: RefCell<Vec<Option<NotificationHandler>>>,
    messages: RefCell<Vec<Option<MessageHandler>>>,
    peer: std::marker::PhantomData<P>,
}

impl<P: Peer> Default for HandlerTable<P> {
    fn default() -> Self {
        Self {
            notifications: RefCell::default(),
            messages: RefCell::default(),
            peer: std::marker::PhantomData,
        }
    }
}

impl<P: Peer> HandlerTable<P> {
    pub(crate) fn subscribe<C: Codec, N>(
        &self,
        handler: impl for<'a> Fn(N::Ref<'a>, NextNotification<N>) + 'static,
    ) where
        N: InboundNotification<C> + NotificationMessage<Sender = P::Remote> + 'static,
    {
        Self::find_slot(&mut self.notifications.borrow_mut(), N::ID)
            .get_or_insert_with(NotificationHandler::new::<C, N>)
            .add::<N>(handler);
    }

    pub(crate) fn handle<C: Codec, M>(
        &self,
        handler: impl Fn(M, ResponderOf<M>, NextMessage<M>) + 'static,
    ) where
        M: InboundMessage<C> + Message<Sender = P::Remote> + 'static,
    {
        Self::find_slot(&mut self.messages.borrow_mut(), M::ID)
            .get_or_insert_with(MessageHandler::new::<C, M>)
            .add::<M>(handler);
    }

    pub(crate) fn handle_ref<C: Codec, M>(
        &self,
        handler: impl for<'a> Fn(M::Ref<'a>, ResponderOf<M>, NextMessage<M>) + 'static,
    ) -> Result<(), HandlerAlreadyRegistered>
    where
        M: InboundMessage<C> + RequestMessage<Sender = P::Remote> + 'static,
        for<'a> M::Ref<'a>: BorrowDecode<'a, C>,
    {
        let mut messages = self.messages.borrow_mut();
        let slot = Self::find_slot(&mut messages, M::ID);

        if slot.is_some() {
            return Err(HandlerAlreadyRegistered);
        }

        *slot = Some(MessageHandler::new_ref::<C, M>(handler));

        Ok(())
    }

    pub(crate) fn handles_notification(&self, type_id: u32) -> bool {
        self.notifications
            .borrow()
            .get(type_id as usize)
            .is_some_and(Option::is_some)
    }

    pub(in crate::channel) fn find_notification(
        &self,
        type_id: u32,
    ) -> Option<NotificationCallback> {
        self.notifications
            .borrow()
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(NotificationHandler::callback)
    }

    pub(in crate::channel) fn find_message(&self, type_id: u32) -> Option<MessageHandlerMeta> {
        self.messages
            .borrow()
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(MessageHandler::meta)
    }

    pub(in crate::channel) fn find_message_dispatch(
        &self,
        type_id: u32,
    ) -> Option<(RequestCallback, u8)> {
        self.messages
            .borrow()
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(|route| (route.callback(), route.refs()))
    }

    fn find_slot<R>(routes: &mut Vec<Option<R>>, id: u32) -> &mut Option<R> {
        let index = id as usize;

        if routes.len() <= index {
            routes.resize_with(index + 1, || None);
        }

        &mut routes[index]
    }
}
