use std::cell::Cell;
use std::rc::Rc;

use duplex_core::ErrorCode;
use duplex_transport::{Scheduler, StartError, Submission};
use typecast_stream::OutboundRecord;

use super::slot::{Receiver, Record, Slot};

struct Link<S> {
    scheduler: S,
    slots: [Slot; 2],
}

impl<S: Scheduler> Link<S> {
    fn schedule(self: &Rc<Self>, index: usize) {
        let slot = &self.slots[index];

        if !slot.is_deliverable() || slot.receiver().is_none() || slot.is_scheduled.replace(true) {
            return;
        }

        let link = Rc::clone(self);

        self.scheduler.defer(Box::new(move || link.deliver(index)));
    }

    fn deliver(self: &Rc<Self>, index: usize) {
        let slot = &self.slots[index];

        slot.is_scheduled.set(false);
        if !slot.is_deliverable() {
            return;
        }

        let Some(receiver) = slot.receiver() else {
            return;
        };
        let record = slot.record.take();

        if let Some(Record { bytes, sequence }) = record {
            let _delivery = Delivery {
                link: self,
                index,
                sequence,
            };

            receiver.receive(bytes);
        } else {
            slot.receiver.take();
            self.slots[1 - index].pending_bytes.set(0);
            receiver.handle_end_of_stream();
        }
    }
}

// A peer handler can panic after the record has been delivered.
struct Delivery<'a, S: Scheduler> {
    link: &'a Rc<Link<S>>,
    index: usize,
    sequence: u64,
}

impl<S: Scheduler> Drop for Delivery<'_, S> {
    fn drop(&mut self) {
        let sender = self.link.slots[1 - self.index].receiver();

        self.link.slots[self.index].pending_bytes.set(0);
        self.link.schedule(self.index);
        if let Some(sender) = sender {
            sender.complete_write(self.sequence);
        }
    }
}

pub(super) struct LinkEnd<S: Scheduler> {
    link: Rc<Link<S>>,
    input: usize,
    is_closed: Cell<bool>,
}

impl<S: Scheduler> LinkEnd<S> {
    pub(super) fn create_pair(scheduler: S) -> (Self, Self) {
        let link = Rc::new(Link {
            scheduler,
            slots: Default::default(),
        });
        let first = Self {
            link: Rc::clone(&link),
            input: 0,
            is_closed: Cell::new(false),
        };
        let second = Self {
            link,
            input: 1,
            is_closed: Cell::new(false),
        };

        (first, second)
    }

    fn input(&self) -> &Slot {
        &self.link.slots[self.input]
    }

    fn output(&self) -> &Slot {
        &self.link.slots[1 - self.input]
    }

    pub(super) fn scheduler(&self) -> &S {
        &self.link.scheduler
    }

    pub(super) fn pending_bytes(&self) -> usize {
        self.output().pending_bytes.get()
    }

    pub(super) fn open(&self, receiver: Rc<dyn Receiver>) -> Result<(), StartError> {
        let input = self.input();

        if self.is_closed.get() || input.is_closed.get() || input.receiver.borrow().is_some() {
            return Err(StartError(ErrorCode::ConnectionLoss));
        }

        input.receiver.replace(Some(receiver));
        // The other end can start first. Its record waits here for this receiver.
        self.link.schedule(self.input);

        Ok(())
    }

    pub(super) fn submit(&self, bytes: OutboundRecord, sequence: u64) -> Submission {
        let output = self.output();

        if self.is_closed.get() || output.record.borrow().is_some() {
            return Submission::Failure(ErrorCode::ConnectionLoss);
        }

        output.pending_bytes.set(bytes.len());
        // The end of the input reports the closure after any record that preceded it.
        if self.input().is_closed.get() {
            return Submission::Pending;
        }

        output.record.replace(Some(Record { bytes, sequence }));
        self.link.schedule(1 - self.input);

        Submission::Pending
    }

    pub(super) fn pause(&self) {
        self.input().is_paused.set(true);
    }

    pub(super) fn resume(&self) {
        self.input().is_paused.set(false);
        self.link.schedule(self.input);
    }

    pub(super) fn close(&self) {
        if self.is_closed.replace(true) {
            return;
        }

        let input = self.input();

        input.receiver.take();
        input.record.take();
        self.output().is_closed.set(true);
        self.link.schedule(1 - self.input);
    }
}

impl<S: Scheduler> Drop for LinkEnd<S> {
    fn drop(&mut self) {
        self.close();
    }
}
