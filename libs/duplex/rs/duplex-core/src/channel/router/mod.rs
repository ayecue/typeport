mod message;
mod notification;
mod pipeline;

use std::cell::RefCell;
use std::rc::Rc;

pub use message::NextMessage;
pub(crate) use message::{MessageHandler, MessageHandlerMeta, StreamMode};
pub use notification::NextNotification;
pub(crate) use notification::NotificationHandler;
use typecast_core::{BorrowDecode, Codec};

use super::connection::PendingConnection;
use super::message::Body;
use super::state::ChannelState;
use crate::codec::{InboundMessage, InboundNotification};
use crate::driver::Driver;
use crate::keys::EntryId;
use crate::protocol::{Exchange, Message, NotificationMessage, Peer, Protocol, RequestMessage};

#[derive(Debug, thiserror::Error)]
#[error("a borrowed request handler must be registered before any other handler for this request")]
pub struct HandlerAlreadyRegistered;

pub(crate) type NotificationDispatch = Rc<dyn Fn(&Body)>;
pub(crate) type MessageDispatch<P, D> = Rc<dyn Fn(&ChannelState<P, D>, EntryId, &Body, bool)>;
pub(crate) type ConnectDispatch<Pr> = Rc<dyn Fn(<Pr as Protocol>::Open, PendingConnection<Pr>)>;

pub(crate) struct HandlerTable<P: Peer, D: Driver> {
    notifications: RefCell<Vec<Option<NotificationHandler>>>,
    messages: RefCell<Vec<Option<MessageHandler<P, D>>>>,
    connect_dispatch: RefCell<Option<ConnectDispatch<P::Protocol>>>,
}

impl<P: Peer, D: Driver> Default for HandlerTable<P, D> {
    fn default() -> Self {
        Self {
            notifications: RefCell::default(),
            messages: RefCell::default(),
            connect_dispatch: RefCell::default(),
        }
    }
}

type Responder<M> = <<M as Message>::Exchange as Exchange>::Responder;

impl<P: Peer, D: Driver> HandlerTable<P, D> {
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
        handler: impl Fn(M, Responder<M>, NextMessage<M>) + 'static,
    ) where
        M: InboundMessage<C> + Message<Sender = P::Remote> + 'static,
    {
        Self::find_slot(&mut self.messages.borrow_mut(), M::ID)
            .get_or_insert_with(MessageHandler::new::<C, M>)
            .add::<M>(handler);
    }

    pub(crate) fn handle_ref<C: Codec, M>(
        &self,
        handler: impl for<'a> Fn(M::Ref<'a>, Responder<M>, NextMessage<M>) + 'static,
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
        *slot = Some(MessageHandler::new_borrowed::<C, M>(handler));
        Ok(())
    }

    pub(crate) fn handle_connect(&self, handler: ConnectDispatch<P::Protocol>) {
        self.connect_dispatch.replace(Some(handler));
    }

    pub(crate) fn connect_dispatch(&self) -> Option<ConnectDispatch<P::Protocol>> {
        self.connect_dispatch.borrow().clone()
    }

    pub(crate) fn handles_notification(&self, type_id: u32) -> bool {
        self.notifications
            .borrow()
            .get(type_id as usize)
            .is_some_and(Option::is_some)
    }

    pub(crate) fn find_notification(&self, type_id: u32) -> Option<NotificationDispatch> {
        self.notifications
            .borrow()
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(NotificationHandler::dispatch)
    }

    pub(crate) fn find_message(&self, type_id: u32) -> Option<MessageHandlerMeta> {
        self.messages
            .borrow()
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(MessageHandler::meta)
    }

    pub(crate) fn find_message_dispatch(
        &self,
        type_id: u32,
    ) -> Option<(MessageDispatch<P, D>, u8)> {
        self.messages
            .borrow()
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(|route| (route.dispatch(), route.refs()))
    }

    fn find_slot<R>(routes: &mut Vec<Option<R>>, id: u32) -> &mut Option<R> {
        let index = id as usize;

        if routes.len() <= index {
            routes.resize_with(index + 1, || None);
        }

        &mut routes[index]
    }
}
