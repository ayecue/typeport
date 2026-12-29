use std::collections::VecDeque;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::Instant;

use tokio::sync::{Mutex, Notify};

use super::grants::{Rotation, Slot};
use super::{Batch, Status, Summary};

#[derive(Default)]
pub(super) struct State {
    pub rotation: Rotation,
    pub queue: VecDeque<(usize, Batch)>,
    pub summary: Summary,
    deadline: Option<Instant>,
}

pub(super) struct Queue {
    pub owners: Vec<Slot>,
    pub identity: AtomicU64,
    pub slots: usize,
    pub state: Mutex<State>,
    stopped: AtomicBool,
    drain_notify: Notify,
}

impl Queue {
    pub fn new(count: usize, slots: usize) -> io::Result<Self> {
        let mut owners = Vec::new();

        owners.try_reserve_exact(count).map_err(io::Error::other)?;
        owners.resize_with(count, Slot::default);

        let mut state = State::default();

        state
            .queue
            .try_reserve_exact(slots)
            .map_err(io::Error::other)?;

        Ok(Self {
            owners,
            identity: AtomicU64::default(),
            slots,
            state: Mutex::new(state),
            stopped: AtomicBool::default(),
            drain_notify: Notify::new(),
        })
    }

    pub fn check(&self) -> Result<(), Status> {
        if self.stopped.load(SeqCst) {
            Err(Status::Failure)
        } else {
            Ok(())
        }
    }

    fn discard(&self, state: &mut State) {
        for (slot, _) in state.queue.drain(..) {
            self.owners[slot].release();
            state.summary.discards += 1;
            state.summary.outstanding -= 1;
        }

        self.drain_notify.notify_waiters();
    }

    pub async fn shutdown(&self, wake: &SyncSender<()>, deadline: Instant) -> Summary {
        let mut state = self.state.lock().await;

        if !self.stopped.swap(true, SeqCst) {
            let _ = wake.try_send(());
        }

        let deadline = state
            .deadline
            .map_or(deadline, |previous| previous.min(deadline));

        state.deadline = Some(deadline);
        if state.summary.outstanding != 0 && Instant::now() < deadline {
            let notification = self.drain_notify.notified();

            drop(state);

            let _ = tokio::time::timeout_at(deadline.into(), notification).await;

            state = self.state.lock().await;
        }

        self.discard(&mut state);

        state.summary
    }

    fn fail(&self, state: &mut State) {
        self.stopped.store(true, SeqCst);
        state.summary.failures += 1;
        self.discard(state);
    }

    pub fn run(
        &self,
        wake: &Receiver<()>,
        initialize: impl FnOnce(),
        mut emit: impl FnMut(&Batch) -> io::Result<()>,
    ) {
        if catch_unwind(AssertUnwindSafe(initialize)).is_err() {
            self.fail(&mut self.state.blocking_lock());

            return;
        }

        while wake.recv().is_ok() {
            let (slot, batch) = {
                let mut state = self.state.blocking_lock();

                if state
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    self.discard(&mut state);

                    return;
                }

                let Some(item) = state.queue.pop_front() else {
                    return;
                };

                item
            };
            let result = catch_unwind(AssertUnwindSafe(|| emit(&batch)));
            let mut state = self.state.blocking_lock();

            self.owners[slot].release();
            state.summary.outstanding -= 1;
            if !matches!(result, Ok(Ok(()))) {
                state.summary.discards += 1;
                if result.is_err() {
                    self.fail(&mut state);

                    return;
                }

                state.summary.failures += 1;
            }

            if self.check().is_err() && state.queue.is_empty() {
                self.drain_notify.notify_waiters();

                return;
            }
        }
    }
}
