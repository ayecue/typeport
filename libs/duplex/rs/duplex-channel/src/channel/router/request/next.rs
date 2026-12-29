use duplex_core::Message;
use duplex_core::definition::ErrorCode;

use crate::binding::{Exchange, ResponderOf};
use crate::channel::router::pipeline::HandlerContainer;

type Handler<M> = dyn Fn(M, ResponderOf<M>, NextMessage<M>);

pub struct NextMessage<M: Message<Exchange: crate::binding::Exchange>> {
    handlers: HandlerContainer<Handler<M>>,
    index: usize,
}

impl<M: Message<Exchange: crate::binding::Exchange>> NextMessage<M> {
    pub(super) fn select_first(handlers: HandlerContainer<Handler<M>>) -> Self {
        Self { handlers, index: 0 }
    }

    pub fn call(self, message: M, responder: ResponderOf<M>) {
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
