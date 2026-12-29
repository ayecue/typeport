use duplex_core::NotificationMessage;

use crate::channel::router::pipeline::HandlerContainer;

type Handler<N> = dyn for<'a> Fn(<N as NotificationMessage>::Ref<'a>, NextNotification<N>);

pub struct NextNotification<N: NotificationMessage> {
    handlers: HandlerContainer<Handler<N>>,
    index: usize,
}

impl<N: NotificationMessage> NextNotification<N> {
    pub(super) fn select_first(handlers: HandlerContainer<Handler<N>>) -> Self {
        Self { handlers, index: 0 }
    }

    pub fn call(self, notification: N::Ref<'_>) {
        let Some(handler) = self.handlers.get(self.index).cloned() else {
            return;
        };
        let next = Self {
            handlers: self.handlers,
            index: self.index + 1,
        };

        handler(notification, next);
    }
}
