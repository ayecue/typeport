use std::rc::Rc;

use duplex_core::{Message, NotificationMessage};

use crate::binding::ResponderOf;
use crate::{NextMessage, NextNotification};

pub trait Dispatch: 'static {
    fn dispatch_message<M: Message<Exchange: crate::binding::Exchange> + 'static>(
        self: Rc<Self>,
        message: M,
        responder: ResponderOf<M>,
        next: NextMessage<M>,
    );

    fn dispatch_notification<N: NotificationMessage + 'static>(
        &self,
        message: N::Ref<'_>,
        next: NextNotification<N>,
    );
}
