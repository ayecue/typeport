use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::SeqCst;

const UNREGISTERED: usize = 0;
const IDLE: usize = 1;
const REQUESTED: usize = 2;
const IN_FLIGHT: usize = 3;
const RETIRING: usize = 4;

#[derive(Default)]
pub(super) struct Slot(AtomicUsize);

impl Slot {
    fn transition(&self, from: usize, to: usize) -> bool {
        self.0.compare_exchange(from, to, SeqCst, SeqCst).is_ok()
    }

    pub fn register(&self) -> bool {
        self.transition(UNREGISTERED, IDLE)
    }

    pub fn request(&self) -> bool {
        self.transition(IDLE, REQUESTED) || self.0.load(SeqCst) == REQUESTED
    }

    // Either the registration or the sink can release its last reference first.
    pub fn retire(&self) {
        if !self.transition(IN_FLIGHT, RETIRING) {
            self.0.store(UNREGISTERED, SeqCst);
        }
    }

    pub fn release(&self) {
        if !self.transition(IN_FLIGHT, IDLE) {
            self.0.store(UNREGISTERED, SeqCst);
        }
    }
}

#[derive(Default)]
pub(super) struct Rotation {
    next: usize,
    turn: u64,
}

impl Rotation {
    pub fn grant(
        &mut self,
        owners: &[Slot],
        slot: usize,
        prior_request: &mut Option<(u64, usize)>,
    ) -> bool {
        for offset in 0..owners.len() {
            let index = (self.next + offset) % owners.len();

            if index == slot {
                owners[slot].0.store(IN_FLIGHT, SeqCst);
                self.next = (slot + 1) % owners.len();
                self.turn = self.turn.wrapping_add(1);

                return true;
            }

            if owners[index].0.load(SeqCst) != REQUESTED {
                continue;
            }

            // Give each earlier requester a chance to tick. A second attempt
            // in the same turn expires its request if it never claimed credit.
            if prior_request.replace((self.turn, index)) != Some((self.turn, index)) {
                return false;
            }

            owners[index].transition(REQUESTED, IDLE);
        }

        unreachable!("registered slot belongs to the rotation")
    }
}
