use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use duplex_core::Role;
use duplex_transport::WeakTransport;

use super::Memory;
use crate::ManualScheduler;
use crate::transport::frames::{AliasTable, Slice};

#[derive(Clone, Default)]
pub struct MemoryQueue(pub(super) Rc<Queue>);

#[derive(Default)]
pub(super) struct Queue {
    pub(super) batches: RefCell<VecDeque<PostedBatch>>,
    pub(super) aliases: RefCell<[AliasTable; 2]>,
    pub(super) scheduler: ManualScheduler,
    pub(super) peers: RefCell<[Option<AttachedPeer>; 2]>,
    pub(super) is_sealed: Cell<bool>,
    pause_flags: Cell<[bool; 2]>,
    pub(super) queued_bytes: Cell<[Option<usize>; 2]>,
    pub(super) deferred_completion: Cell<Option<usize>>,
}

pub(super) struct PostedBatch {
    pub(super) destination_index: usize,
    pub(super) batch: Rc<[u8]>,
    pub(super) slices: Vec<Slice>,
}

pub(super) struct AttachedPeer {
    pub(super) role: Role,
    pub(super) transport: WeakTransport<Memory>,
}

impl MemoryQueue {
    pub(super) fn find_peer_index(&self, role: Role) -> Option<usize> {
        self.0
            .peers
            .borrow()
            .iter()
            .position(|peer| peer.as_ref().is_some_and(|peer| peer.role == role))
    }

    pub(super) fn peer(&self, role: Role) -> WeakTransport<Memory> {
        self.0
            .peers
            .borrow()
            .iter()
            .flatten()
            .find(|peer| peer.role == role)
            .expect("the role has a transport")
            .transport
            .clone()
    }

    #[must_use]
    pub fn is_paused(&self, role: Role) -> bool {
        self.find_peer_index(role)
            .is_some_and(|index| self.0.pause_flags.get()[index])
    }

    /// The driver of `role` reports `queued_bytes` plus the batches it sends from now on.
    pub fn stall(&self, role: Role, queued_bytes: usize) {
        self.set_queued_bytes(role, Some(queued_bytes));
    }

    pub fn resume(&self, role: Role) {
        self.set_queued_bytes(role, None);
    }

    pub fn notify_capacity(&self, role: Role) {
        self.peer(role).resume_writes();
    }

    pub fn defer_completion(&self, role: Role) {
        self.0.deferred_completion.set(self.find_peer_index(role));
    }

    fn set_queued_bytes(&self, role: Role, queued_bytes: Option<usize>) {
        let index = self
            .find_peer_index(role)
            .expect("the role has a transport");
        let mut counts = self.0.queued_bytes.get();

        counts[index] = queued_bytes;
        self.0.queued_bytes.set(counts);
    }

    pub(super) fn set_pause(&self, index: usize, is_paused: bool) {
        let mut flags = self.0.pause_flags.get();

        flags[index] = is_paused;
        self.0.pause_flags.set(flags);
    }
}
