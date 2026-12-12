use std::rc::Rc;

use crate::{Exchange, Message, NextMessage, NextNotification, NotificationMessage};

pub type ResponderOf<M> = <<M as Message>::Exchange as Exchange>::Responder;

pub trait Dispatch: 'static {
    fn dispatch_message<M: Message + 'static>(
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
