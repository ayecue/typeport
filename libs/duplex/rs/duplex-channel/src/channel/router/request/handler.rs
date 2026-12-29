use std::any::Any;
use std::rc::Rc;

use duplex_core::{ExchangeShape, Message, RequestMessage};
use duplex_transport::frame::Rejection;
use typecast_core::{BorrowDecode, Codec};

use super::{MessageHandlerMeta, NextMessage, RequestStart, StreamMode};
use crate::binding::{BodyReader, Exchange, InboundMessage, ResponderOf};
use crate::channel::router::pipeline::Pipeline;
use crate::codec::Body;
use crate::keys::EntryId;

type Handler<M> = dyn Fn(M, ResponderOf<M>, NextMessage<M>);

pub(in crate::channel) type RequestCallback = Rc<dyn Fn(&dyn RequestStart, EntryId, &Body, bool)>;

pub(in crate::channel) struct MessageHandler {
    callback: RequestCallback,
    chain: Rc<dyn Any>,
    meta: MessageHandlerMeta,
    refs: u8,
}

impl MessageHandler {
    pub(in crate::channel) fn new<C: Codec, M: InboundMessage<C> + 'static>() -> Self {
        let chain: Rc<Pipeline<Handler<M>>> = Rc::default();
        let route = Rc::clone(&chain);

        Self::with_callback::<M>(
            chain,
            Rc::new(move |dispatch, id, body, reads| {
                match BodyReader::new(body).decode_message::<C, M>() {
                    Ok(message) => {
                        let Some(exchange) =
                            dispatch.start_request(id, reads, M::Exchange::RESPONDER_REFS)
                        else {
                            return;
                        };
                        let responder = M::create_responder(&exchange);

                        NextMessage::select_first(route.handlers()).call(message, responder);
                    }
                    Err(error) => dispatch.reject_request(
                        id,
                        Rejection::from_error(&error),
                        M::Exchange::RESPONDER_REFS,
                    ),
                }
            }),
        )
    }

    pub(in crate::channel) fn new_ref<C: Codec, M>(
        handler: impl for<'a> Fn(M::Ref<'a>, ResponderOf<M>, NextMessage<M>) + 'static,
    ) -> Self
    where
        M: InboundMessage<C> + RequestMessage + 'static,
        for<'a> M::Ref<'a>: BorrowDecode<'a, C>,
    {
        let chain: Rc<Pipeline<Handler<M>>> = Rc::default();
        let route = Rc::clone(&chain);

        Self::with_callback::<M>(
            chain,
            Rc::new(move |dispatch, id, body, reads| {
                match BodyReader::new(body).decode_request_ref::<C, M::Ref<'_>>() {
                    Ok(message) => {
                        let Some(exchange) =
                            dispatch.start_request(id, reads, M::Exchange::RESPONDER_REFS)
                        else {
                            return;
                        };
                        let responder = M::create_responder(&exchange);

                        handler(
                            message,
                            responder,
                            NextMessage::select_first(route.handlers()),
                        );
                    }
                    Err(error) => dispatch.reject_request(
                        id,
                        Rejection::from_error(&error),
                        M::Exchange::RESPONDER_REFS,
                    ),
                }
            }),
        )
    }

    fn with_callback<M: Message<Exchange: crate::binding::Exchange> + 'static>(
        chain: Rc<Pipeline<Handler<M>>>,
        callback: RequestCallback,
    ) -> Self {
        Self {
            callback,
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

    pub(in crate::channel) fn add<M: Message<Exchange: crate::binding::Exchange> + 'static>(
        &self,
        handler: impl Fn(M, ResponderOf<M>, NextMessage<M>) + 'static,
    ) {
        if let Some(chain) = self.chain.downcast_ref::<Pipeline<Handler<M>>>() {
            chain.add(Rc::new(handler));
        }
    }

    pub(in crate::channel) fn meta(&self) -> MessageHandlerMeta {
        self.meta
    }

    pub(in crate::channel) fn callback(&self) -> RequestCallback {
        Rc::clone(&self.callback)
    }

    pub(in crate::channel) fn refs(&self) -> u8 {
        self.refs
    }
}
