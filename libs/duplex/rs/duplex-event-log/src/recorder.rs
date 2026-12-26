use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use duplex_core::Role;
use duplex_transport::{
    EventKind, EventSink, EventSinkFactory, OpeningState, RouteEvents, TransportEnd,
    TransportOptions,
};

use super::{LogEvent, LogLevel};

pub trait EventLogOptions: Sized {
    fn with_logging(self, filter: LogLevel, capacity: usize) -> Result<Self, InvalidLogCapacity>;
}

impl EventLogOptions for TransportOptions {
    fn with_logging(self, filter: LogLevel, capacity: usize) -> Result<Self, InvalidLogCapacity> {
        if !(1..=1024).contains(&capacity) {
            return Err(InvalidLogCapacity);
        }

        Ok(self.with_event_sink(Factory { filter, capacity }))
    }
}

#[derive(Debug)]
struct Factory {
    filter: LogLevel,
    capacity: usize,
}

impl EventSinkFactory for Factory {
    fn create(&self) -> Rc<dyn EventSink> {
        EventLog::new(self.filter, self.capacity)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("log capacity must be between 1 and 1024")]
pub struct InvalidLogCapacity;

pub(crate) struct EventLog {
    filter: LogLevel,
    capacity: usize,
    pub(super) entries: RefCell<VecDeque<LogEvent>>,
    pub(super) taken: Cell<bool>,
    sequence: Cell<u64>,
    pub(super) lost: Cell<u64>,
    pub(super) end_details: Cell<Option<TransportEnd>>,
    pub(super) finished: Cell<bool>,
}

impl EventLog {
    fn new(filter: LogLevel, capacity: usize) -> Rc<Self> {
        Rc::new(Self {
            filter,
            capacity,
            entries: RefCell::new(VecDeque::with_capacity(capacity)),
            taken: Cell::default(),
            sequence: Cell::default(),
            lost: Cell::default(),
            end_details: Cell::default(),
            finished: Cell::default(),
        })
    }

    fn record(&self, mut event: LogEvent) {
        if event.level() < self.filter || self.finished.get() {
            return;
        }

        let mut entries = self.entries.borrow_mut();

        if entries.len() == self.capacity {
            entries.pop_front();
            self.lost.update(|n| n.saturating_add(1));
        }

        event.sequence = self.sequence.get().saturating_add(1);
        self.sequence.set(event.sequence);
        entries.push_back(event);
    }
}

impl EventSink for EventLog {
    fn bind(self: Rc<Self>, channel: u32, role: Role) -> Box<dyn RouteEvents> {
        Box::new(Route {
            log: self,
            channel,
            role,
            sequence: Cell::default(),
        })
    }

    fn begin_end(&self, end: TransportEnd) {
        self.end_details.set(Some(end));
    }

    fn finish(&self) {
        let Some(end) = self.end_details.get() else {
            return;
        };

        self.record(LogEvent {
            sequence: 0,
            kind: EventKind::TransportEnded(end),
            channel: None,
            role: None,
            session: None,
            phase: None,
        });
        self.finished.set(true);
    }
}

struct Route {
    log: Rc<EventLog>,
    channel: u32,
    role: Role,
    sequence: Cell<u64>,
}

impl RouteEvents for Route {
    fn record(&self, phase: OpeningState, kind: EventKind) {
        // Activation advances the sequence even when the level filter excludes it.
        if matches!(kind, EventKind::SessionActivated { .. }) {
            self.sequence.update(|n| n.saturating_add(1));
        }

        self.log.record(LogEvent {
            sequence: 0,
            kind,
            channel: Some(self.channel),
            role: Some(self.role),
            session: (phase == OpeningState::Active).then(|| self.sequence.get()),
            phase: Some(phase),
        });
    }
}
