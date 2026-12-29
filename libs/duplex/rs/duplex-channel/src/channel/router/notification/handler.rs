use std::any::Any;
use std::rc::Rc;

use duplex_core::NotificationMessage;
use typecast_core::Codec;

use super::NextNotification;
use crate::binding::{BodyReader, InboundNotification};
use crate::channel::router::pipeline::Pipeline;
use crate::codec::Body;

type Handler<N> = dyn for<'a> Fn(<N as NotificationMessage>::Ref<'a>, NextNotification<N>);

pub(in crate::channel) type NotificationCallback = Rc<dyn Fn(&Body) -> bool>;

pub(in crate::channel) struct NotificationHandler {
    callback: NotificationCallback,
    chain: Rc<dyn Any>,
}

impl NotificationHandler {
    pub(in crate::channel) fn new<C: Codec, N: InboundNotification<C> + 'static>() -> Self {
        let chain: Rc<Pipeline<Handler<N>>> = Rc::default();
        let route = Rc::clone(&chain);

        Self {
            callback: Rc::new(move |body| {
                if let Ok(notification) = BodyReader::new(body).decode_ref::<C, N>() {
                    NextNotification::select_first(route.handlers()).call(notification);

                    return true;
                }

                false
            }),
            chain,
        }
    }

    pub(in crate::channel) fn add<N: NotificationMessage + 'static>(
        &self,
        handler: impl for<'a> Fn(N::Ref<'a>, NextNotification<N>) + 'static,
    ) {
        if let Some(chain) = self.chain.downcast_ref::<Pipeline<Handler<N>>>() {
            chain.add(Rc::new(handler));
        }
    }

    pub(in crate::channel) fn callback(&self) -> NotificationCallback {
        Rc::clone(&self.callback)
    }
}
