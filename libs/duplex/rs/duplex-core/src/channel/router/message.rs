use std::any::Any;
use std::rc::Rc;

use typecast_core::{BorrowDecode, Codec};

use super::MessageDispatch as Dispatch;
use super::pipeline::{HandlerContainer, Pipeline};
use crate::codec::InboundMessage;
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::frame::Rejection;
use crate::protocol::{Exchange, Message, Peer, RequestMessage};

type Responder<M> = <<M as Message>::Exchange as Exchange>::Responder;
type Handler<M> = dyn Fn(M, Responder<M>, NextMessage<M>);

pub struct NextMessage<M: Message> {
    handlers: HandlerContainer<Handler<M>>,
    index: usize,
}

impl<M: Message> NextMessage<M> {
    fn select_first(handlers: HandlerContainer<Handler<M>>) -> Self {
        Self { handlers, index: 0 }
    }

    pub fn call(self, message: M, responder: Responder<M>) {
        let Some(handler) = self.handlers.get(self.index).cloned() else {
            return M::Exchange::reject(responder, ErrorCode::UnhandledMessage);
        };
        let next = Self {
            handlers: self.handlers,
            index: self.index + 1,
        };

        handler(message, responder, next);
    }
}

pub(crate) struct MessageHandler<P: Peer, D: Driver> {
    dispatch: Dispatch<P, D>,
    chain: Rc<dyn Any>,
    meta: MessageHandlerMeta,
    refs: u8,
}

#[derive(Clone, Copy)]
pub(crate) enum StreamMode {
    No,
    Items { max_size: Option<u32> },
}

#[derive(Clone, Copy)]
pub(crate) struct MessageHandlerMeta {
    pub(crate) stream_mode: StreamMode,
    pub(crate) has_response: bool,
}

impl<P: Peer, D: Driver> MessageHandler<P, D> {
    pub(crate) fn new<C: Codec, M: InboundMessage<C> + 'static>() -> Self {
        let chain: Rc<Pipeline<Handler<M>>> = Rc::default();
        let route = Rc::clone(&chain);

        Self::with_dispatch::<M>(
            chain,
            Rc::new(
                move |channel, id, body, reads| match body.decode_message::<C, M>() {
                    Ok(message) => {
                        let exchange = channel.start_exchange(id, reads);
                        let responder = M::create_responder(&exchange);

                        NextMessage::select_first(route.handlers()).call(message, responder);
                    }
                    Err(error) => channel.handle_message_rejection(
                        id,
                        Rejection::from_error(&error),
                        M::Exchange::RESPONDER_REFS,
                    ),
                },
            ),
        )
    }

    pub(crate) fn new_borrowed<C: Codec, M>(
        handler: impl for<'a> Fn(M::Ref<'a>, Responder<M>, NextMessage<M>) + 'static,
    ) -> Self
    where
        M: InboundMessage<C> + RequestMessage + 'static,
        for<'a> M::Ref<'a>: BorrowDecode<'a, C>,
    {
        let chain: Rc<Pipeline<Handler<M>>> = Rc::default();
        let route = Rc::clone(&chain);

        Self::with_dispatch::<M>(
            chain,
            Rc::new(move |channel, id, body, reads| {
                match body.decode_request_ref::<C, M::Ref<'_>>() {
                    Ok(message) => {
                        let exchange = channel.start_exchange(id, reads);
                        let responder = M::create_responder(&exchange);

                        handler(
                            message,
                            responder,
                            NextMessage::select_first(route.handlers()),
                        );
                    }
                    Err(error) => channel.handle_message_rejection(
                        id,
                        Rejection::from_error(&error),
                        M::Exchange::RESPONDER_REFS,
                    ),
                }
            }),
        )
    }

    fn with_dispatch<M: Message + 'static>(
        chain: Rc<Pipeline<Handler<M>>>,
        dispatch: Dispatch<P, D>,
    ) -> Self {
        Self {
            dispatch,
            chain,
            meta: MessageHandlerMeta {
                stream_mode: if M::Exchange::HAS_MESSAGE_STREAM {
                    StreamMode::Items {
                        max_size: M::REQUIREMENTS.message_item_size,
                    }
                } else {
                    StreamMode::No
                },
                has_response: M::Exchange::HAS_RESPONSE_STREAM,
            },
            refs: M::Exchange::RESPONDER_REFS,
        }
    }

    pub(crate) fn add<M: Message + 'static>(
        &self,
        handler: impl Fn(M, Responder<M>, NextMessage<M>) + 'static,
    ) {
        if let Some(chain) = self.chain.downcast_ref::<Pipeline<Handler<M>>>() {
            chain.add(Rc::new(handler));
        }
    }

    pub(crate) fn meta(&self) -> MessageHandlerMeta {
        self.meta
    }

    pub(crate) fn dispatch(&self) -> Dispatch<P, D> {
        Rc::clone(&self.dispatch)
    }

    pub(crate) fn refs(&self) -> u8 {
        self.refs
    }
}
