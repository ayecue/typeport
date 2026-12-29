use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_core::Peer;
use duplex_scheduler::{Clock, Scheduler};
use duplex_transport::endpoint::WeakEndpoint;
use duplex_transport::{Driver, TimerOf};

use crate::channel::options::ChannelSettings;
use crate::exchange::ExchangeStore;
use crate::keys::EntryId;

pub(in crate::channel) struct DeadlineTimer<D: Driver> {
    deadline: RefCell<Option<(Duration, TimerOf<D>)>>,
}

impl<D: Driver> Default for DeadlineTimer<D> {
    fn default() -> Self {
        Self {
            deadline: RefCell::new(None),
        }
    }
}

impl<D: Driver> DeadlineTimer<D> {
    pub(in crate::channel) fn clear(&self) {
        self.deadline.take();
    }

    pub(in crate::channel) fn find_timeout<P: Peer>(
        settings: &ChannelSettings,
        type_id: u32,
    ) -> Option<Duration> {
        <P::Remote as Peer>::TIMEOUTS
            .get(type_id as usize)
            .copied()
            .flatten()
            .or(settings.timeout)
    }

    pub(in crate::channel) fn current_time(transport: &Rc<WeakEndpoint<D>>) -> Option<Duration> {
        Some(transport.upgrade()?.scheduler().now())
    }

    pub(in crate::channel) fn compute_deadline<P: Peer>(
        transport: &Rc<WeakEndpoint<D>>,
        settings: &ChannelSettings,
        type_id: u32,
    ) -> Option<Duration> {
        let timeout = Self::find_timeout::<P>(settings, type_id)?;

        Some(Self::current_time(transport)? + timeout)
    }

    pub(in crate::channel) fn schedule(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
        at: Duration,
        on_due: impl FnOnce() + 'static,
    ) {
        if self
            .deadline
            .borrow()
            .as_ref()
            .is_some_and(|(due_at, _)| *due_at <= at)
        {
            return;
        }

        let Some(transport) = transport.upgrade() else {
            return;
        };
        let scheduler = transport.scheduler();
        let timer =
            scheduler.schedule_timeout(at.saturating_sub(scheduler.now()), Box::new(on_due));

        // A scheduler callback may already have scheduled an earlier exchange.
        if self
            .deadline
            .borrow()
            .as_ref()
            .is_none_or(|(due, _)| at < *due)
        {
            self.deadline.replace(Some((at, timer)));
        }
    }

    pub(in crate::channel) fn handle_due(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
        store: &ExchangeStore,
        mut reject: impl FnMut(EntryId),
        schedule_next: impl FnOnce(Duration),
    ) {
        self.deadline.take();

        let Some(now) = Self::current_time(transport) else {
            return;
        };
        let due = store.deadlines().collect_due(now);

        for id in due {
            // Rejecting another exchange may have woken a handler and refreshed this one.
            if store.deadlines().is_due(id, now) {
                reject(id);
            }
        }

        if let Some(next) = store.deadlines().next_deadline() {
            schedule_next(next);
        }
    }
}
