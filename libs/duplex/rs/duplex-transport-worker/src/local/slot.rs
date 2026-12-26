use std::cell::{Cell, RefCell};
use std::rc::Rc;

use duplex_transport::{Driver, WeakTransport};

/// Erases the attachment type of an end. The two ends of a pair usually differ in it.
pub(super) trait Receiver {
    fn receive(&self, bytes: Vec<u8>);
    fn complete_write(&self, sequence: u64);
    fn handle_end_of_stream(&self);
}

impl<D: Driver> Receiver for WeakTransport<D> {
    fn receive(&self, bytes: Vec<u8>) {
        WeakTransport::receive(self, bytes);
    }

    fn complete_write(&self, sequence: u64) {
        WeakTransport::complete_write(self, sequence);
    }

    fn handle_end_of_stream(&self) {
        WeakTransport::handle_end_of_stream(self);
    }
}

pub(super) struct Record {
    pub(super) bytes: Vec<u8>,
    pub(super) sequence: u64,
}

/// One direction of a pair. `receiver` is the end that reads from it.
#[derive(Default)]
pub(super) struct Slot {
    pub(super) receiver: RefCell<Option<Rc<dyn Receiver>>>,
    pub(super) record: RefCell<Option<Record>>,
    pub(super) pending_bytes: Cell<usize>,
    pub(super) is_paused: Cell<bool>,
    pub(super) is_scheduled: Cell<bool>,
    pub(super) is_closed: Cell<bool>,
}

impl Slot {
    /// A closed direction reports its end only after the reader has taken the last record.
    pub(super) fn is_deliverable(&self) -> bool {
        if self.record.borrow().is_some() {
            !self.is_paused.get()
        } else {
            self.is_closed.get()
        }
    }

    pub(super) fn receiver(&self) -> Option<Rc<dyn Receiver>> {
        self.receiver.borrow().clone()
    }
}
