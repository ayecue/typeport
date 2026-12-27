use std::any::Any;
use std::cell::Cell;
use std::time::Duration;

use duplex_strategy::{Delivery, Strategy};
use rustc_hash::FxHashMap;

use crate::frame::Route;
use crate::output::delivery::storage::{Binding, Storage};

pub(super) struct Advance {
    pub(super) through: Duration,
    pub(super) did_return: bool,
    pub(super) can_repeat: bool,
}

#[derive(Default)]
pub(in crate::output::delivery) struct DeliveryRegistry {
    pub(super) strategies: Vec<Box<dyn Delivery>>,
    pub(super) advances: Vec<Option<Advance>>,
    pub(super) bindings: FxHashMap<(Route, u32), Binding>,
    pub(super) storage: Storage,
    cursor: usize,
}

impl DeliveryRegistry {
    pub(in crate::output::delivery) fn push_strategy<S: Strategy>(&mut self, strategy: S) {
        self.strategies.push(Box::new(strategy));
        self.advances.push(None);
    }

    pub(in crate::output::delivery) fn strategy<S: Strategy>(&self) -> Option<&S> {
        self.strategies
            .iter()
            .find_map(|s| (s.as_ref() as &dyn Any).downcast_ref())
    }

    pub(in crate::output::delivery) fn strategy_count(&self) -> usize {
        self.strategies.len()
    }

    pub(in crate::output::delivery) fn cursor(&self) -> usize {
        self.cursor
    }

    pub(in crate::output::delivery) fn set_cursor(&mut self, cursor: usize) {
        self.cursor = cursor;
    }

    pub(in crate::output::delivery) fn bytes(&self) -> usize {
        self.storage.bytes()
    }

    pub(in crate::output::delivery) fn is_ready(&self) -> bool {
        self.storage.bytes() != 0 && self.strategies.iter().any(|s| s.is_ready())
    }

    pub(in crate::output::delivery) fn deadline(&self) -> Option<Duration> {
        self.strategies
            .iter()
            .zip(&self.advances)
            .filter_map(|(strategy, advance)| {
                strategy
                    .deadline()
                    .filter(|due| advance.as_ref().is_none_or(|last| *due > last.through))
            })
            .min()
    }

    pub(in crate::output::delivery) fn advance_owner(
        &mut self,
        owner: usize,
        now: Duration,
        wrote: &Cell<bool>,
    ) {
        let strategy = &mut self.strategies[owner];
        let Some(due) = strategy.deadline().filter(|due| *due <= now) else {
            self.advances[owner] = None;

            return;
        };

        // A stale deadline cannot schedule itself, but a later flush can still expire frames.
        if let Some(last) = &self.advances[owner]
            && (now <= last.through || (due <= last.through && !last.can_repeat))
        {
            return;
        }

        // A panic or a write from inside advance must not repeat on the resulting timer or flush.
        let advance = self.advances[owner].insert(Advance {
            through: now,
            did_return: false,
            can_repeat: false,
        });

        wrote.set(false);
        strategy.advance(now, &mut |id| {
            if self
                .storage
                .find(id)
                .is_some_and(|f| f.binding.owner == owner)
            {
                self.storage.remove(id);
            }
        });
        advance.did_return = true;
        advance.can_repeat = !wrote.get();
    }

    pub(in crate::output::delivery) fn flush(
        &mut self,
        route: Route,
        mut stop: impl FnMut() -> bool,
    ) {
        for (&(r, _), b) in &self.bindings {
            if stop() {
                break;
            }

            if route == r {
                self.advances[b.owner] = None;
                self.strategies[b.owner].flush(b.id);
            }
        }
    }
}

impl Drop for DeliveryRegistry {
    fn drop(&mut self) {
        self.release_all();
    }
}
