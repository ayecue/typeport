use std::rc::Rc;

use duplex_transport::{Driver, Transport, TransportEnd};

use super::LogEvent;
use super::recorder::EventLog;

pub trait EventLogExt {
    fn take_log_reader(&self) -> Option<LogReader>;
}

impl<D: Driver> EventLogExt for Transport<D> {
    fn take_log_reader(&self) -> Option<LogReader> {
        let log = self.event_recorder()?.downcast::<EventLog>().ok()?;

        (!log.taken.replace(true)).then_some(LogReader(log))
    }
}

pub struct LogReader(pub(super) Rc<EventLog>);

impl LogReader {
    pub fn read(&mut self, limit: usize) -> Vec<LogEvent> {
        let mut entries = self.0.entries.borrow_mut();
        let count = entries.len().min(limit);

        entries.drain(..count).collect()
    }

    pub fn lost_events(&self) -> u64 {
        self.0.eviction_count.get()
    }

    pub fn unread_events(&self) -> usize {
        self.0.entries.borrow().len()
    }

    pub fn end_details(&self) -> Option<TransportEnd> {
        self.0.end_details.get()
    }

    pub fn is_finished(&self) -> bool {
        self.0.finished.get() || Rc::strong_count(&self.0) == 1
    }
}
