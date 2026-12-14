use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Weak;
use std::sync::mpsc as std_mpsc;

use tokio::sync::mpsc;

use super::job::{Call, Job};

/// Dispatches one call at a time to the handler thread.
pub(super) struct Dispatcher<S: 'static> {
    calls: RefCell<Option<std_mpsc::Sender<Call<S>>>>,
    queue: RefCell<VecDeque<Job<S>>>,
    is_busy: Cell<bool>,
}

impl<S: 'static> Dispatcher<S> {
    pub(super) fn new(calls: std_mpsc::Sender<Call<S>>) -> Self {
        Self {
            calls: RefCell::new(Some(calls)),
            queue: RefCell::default(),
            is_busy: Cell::new(false),
        }
    }

    pub(super) fn enqueue(&self, job: Job<S>) {
        self.queue.borrow_mut().push_back(job);
        self.dispatch_next();
    }

    fn dispatch_next(&self) {
        while !self.is_busy.get() {
            let Some(next) = self.queue.borrow_mut().pop_front() else {
                return;
            };

            if (next.is_complete)() {
                continue;
            }

            if let Some(calls) = &*self.calls.borrow()
                && calls.send(next.call).is_ok()
            {
                self.is_busy.set(true);
            }
        }
    }

    pub(super) async fn release_finishes(
        dispatcher: Weak<Self>,
        mut finishes: mpsc::UnboundedReceiver<()>,
    ) {
        while finishes.recv().await.is_some() {
            let Some(dispatcher) = dispatcher.upgrade() else {
                return;
            };

            dispatcher.is_busy.set(false);
            dispatcher.dispatch_next();
        }
    }

    /// The handler thread exits after its current call.
    pub(super) fn close(&self) {
        self.calls.borrow_mut().take();
        self.queue.borrow_mut().clear();
    }
}
