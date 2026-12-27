use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use duplex_core::Role;
use duplex_transport::Transport;

use super::state::PostedBatch;
use super::{Memory, MemoryQueue};
use crate::future::Executor;
use crate::transport::frames::Slice;

impl MemoryQueue {
    #[must_use]
    pub fn transport(&self, role: Role) -> Transport<Memory> {
        self.peer(role)
            .upgrade()
            .expect("the transport is still attached")
    }

    pub fn deliver(&self) -> usize {
        let mut steps = 0;

        while self.step() {
            steps += 1;
        }

        steps
    }

    pub fn drive<F: Future>(&self, future: F) -> F::Output {
        let mut future = pin!(future);

        loop {
            if let Poll::Ready(output) = Executor::poll(&mut future) {
                return output;
            }

            assert!(self.deliver() > 0, "the future waits for no batch");
        }
    }

    pub fn drive_with<F: Future>(&self, future: F, mut round_callback: impl FnMut()) -> F::Output {
        const ROUNDS: usize = 100_000;
        let mut future = pin!(future);

        for _ in 0..ROUNDS {
            if let Poll::Ready(output) = Executor::poll(&mut future) {
                return output;
            }

            round_callback();
            self.deliver();
        }

        panic!("the future still waits after {ROUNDS} rounds");
    }

    pub fn step(&self) -> bool {
        self.step_bytes().is_some()
    }

    pub fn deliver_bytes(&self) -> Vec<Vec<u8>> {
        std::iter::from_fn(|| self.step_bytes().map(|batch| batch.to_vec())).collect()
    }

    pub fn seal(&self) {
        self.0.is_sealed.set(true);
    }

    fn step_bytes(&self) -> Option<Rc<[u8]>> {
        self.run_tasks();

        let PostedBatch {
            destination_index: destination,
            batch,
            ..
        } = self.0.batches.borrow_mut().pop_front()?;
        let transport = self.0.peers.borrow()[destination]
            .as_ref()
            .map(|peer| peer.transport.clone());

        if let Some(transport) = transport {
            transport.receive(Rc::clone(&batch));
        }

        Some(batch)
    }

    pub fn run_tasks(&self) {
        while self.run_task() {}
    }

    pub fn run_task(&self) -> bool {
        self.0.scheduler.run_task()
    }

    pub fn post(&self, role: Role, batch: Vec<u8>) {
        if let Some(destination) = self.find_peer_index(role) {
            self.push(destination, batch.into());
        }
    }

    #[must_use]
    pub fn queued_batches(&self) -> Vec<Vec<u8>> {
        self.run_tasks();

        self.0
            .batches
            .borrow()
            .iter()
            .map(|entry| entry.batch.to_vec())
            .collect()
    }

    #[must_use]
    pub fn queued_slices(&self) -> Vec<Slice> {
        self.run_tasks();

        self.0
            .batches
            .borrow()
            .iter()
            .flat_map(|entry| entry.slices.iter().cloned())
            .collect()
    }

    pub fn take(&self) -> Vec<Vec<u8>> {
        self.run_tasks();

        self.take_batches()
    }

    pub fn advance(&self, duration: Duration) {
        self.0.scheduler.advance(duration);
    }

    #[must_use]
    pub fn timers(&self) -> Vec<Duration> {
        self.0.scheduler.intervals()
    }

    pub fn take_batches(&self) -> Vec<Vec<u8>> {
        self.0
            .batches
            .borrow_mut()
            .drain(..)
            .map(|entry| entry.batch.to_vec())
            .collect()
    }

    pub(super) fn push(&self, destination: usize, batch: Rc<[u8]>) {
        let slices = if self.0.is_sealed.get() {
            Vec::new()
        } else {
            self.0.aliases.borrow_mut()[destination].read(&batch)
        };

        self.0.batches.borrow_mut().push_back(PostedBatch {
            destination_index: destination,
            batch,
            slices,
        });
    }
}
