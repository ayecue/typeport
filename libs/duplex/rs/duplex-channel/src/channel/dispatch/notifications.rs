use duplex_core::Peer;
use duplex_transport::Driver;
use typedef_core::Validation;

use crate::channel::lifecycle::SessionLifecycle;
use crate::channel::router::HandlerTable;
use crate::exchange::ExchangeStore;
use crate::keys::NotificationId;

pub(in crate::channel) struct NotificationDispatch<'a, P: Peer, D: Driver> {
    store: &'a ExchangeStore,
    handlers: &'a HandlerTable<P>,
    lifecycle: &'a SessionLifecycle<D>,
    validates_input: bool,
}

impl<'a, P: Peer, D: Driver> NotificationDispatch<'a, P, D> {
    pub(in crate::channel) fn new(
        store: &'a ExchangeStore,
        handlers: &'a HandlerTable<P>,
        lifecycle: &'a SessionLifecycle<D>,
        validates_input: bool,
    ) -> Self {
        Self {
            store,
            handlers,
            lifecycle,
            validates_input,
        }
    }

    pub(in crate::channel) fn handle_notification(&self, id: NotificationId) {
        let Some(mut notification) = self.store.take_notification(id) else {
            return;
        };

        if !self.lifecycle.is_current(notification.connection) {
            return;
        }

        let Some(dispatch) = self.handlers.find_notification(notification.type_id) else {
            return;
        };
        let valid = !self.validates_input
            || notification
                .body
                .validate(&Validation::Any, notification.limit)
                .is_ok();

        if !(valid && dispatch(&notification.body))
            && let Some(observer) = self
                .lifecycle
                .monitor
                .as_ref()
                .and_then(|monitor| monitor.observer.as_ref())
        {
            observer.publish(crate::ChannelFact::InvalidNotification);
        }
    }
}
