use std::any::Any;
use std::rc::Rc;

use duplex_channel::{Dispatch, NextMessage, NextNotification, Responder};
use duplex_test_support::fixtures::calculator_provider::Add;

pub(crate) struct Sum;

impl Dispatch for Sum {
    fn dispatch_message<M: duplex_core::Message<Exchange: duplex_channel::Exchange> + 'static>(
        self: Rc<Self>,
        message: M,
        responder: duplex_channel::ResponderOf<M>,
        _next: NextMessage<M>,
    ) {
        let message = &message as &dyn Any;

        if let Some(add) = message.downcast_ref::<Add>() {
            let responder = (Box::new(responder) as Box<dyn Any>)
                .downcast::<Responder<i64>>()
                .expect("Add has an i64 responder");

            responder.respond(add.a + add.b);
        } else {
            unreachable!("unexpected message")
        }
    }

    fn dispatch_notification<N: duplex_core::NotificationMessage + 'static>(
        &self,
        message: N::Ref<'_>,
        next: NextNotification<N>,
    ) {
        next.call(message);
    }
}

pub(crate) struct ForwardDispatch;

impl Dispatch for ForwardDispatch {
    fn dispatch_message<M: duplex_core::Message<Exchange: duplex_channel::Exchange> + 'static>(
        self: Rc<Self>,
        message: M,
        responder: duplex_channel::ResponderOf<M>,
        next: NextMessage<M>,
    ) {
        next.call(message, responder);
    }

    fn dispatch_notification<N: duplex_core::NotificationMessage + 'static>(
        &self,
        message: N::Ref<'_>,
        next: NextNotification<N>,
    ) {
        next.call(message);
    }
}
