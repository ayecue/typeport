use std::cell::Cell;
use std::sync::mpsc;
use std::thread::{self, ThreadId};

/// `!Send` state for thread-affinity tests.
pub struct Counter {
    pub count: Cell<u32>,
    pub drop_report: Option<mpsc::Sender<ThreadId>>,
}

impl Counter {
    pub fn new() -> Self {
        Self {
            count: Cell::new(0),
            drop_report: None,
        }
    }

    pub fn with_drop_report(drop_report: mpsc::Sender<ThreadId>) -> Self {
        Self {
            count: Cell::new(0),
            drop_report: Some(drop_report),
        }
    }

    pub fn increment(&self) -> u32 {
        self.count.set(self.count.get() + 1);

        self.count.get()
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        if let Some(drop_report) = &self.drop_report {
            let _ = drop_report.send(thread::current().id());
        }
    }
}
