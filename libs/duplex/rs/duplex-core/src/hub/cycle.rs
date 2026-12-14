use std::rc::Rc;
use std::time::Duration;

use super::{HubState, ProcessResult, ScheduleTarget};
use crate::keys::TransportId;

const CYCLE_WORK: usize = 1024;
const CYCLE_TIME: Duration = Duration::from_millis(1);
const CLOCK_EVERY: usize = 64;
const TURN: usize = 16;

impl HubState {
    pub(crate) fn enqueue(&self, transport: TransportId, joins: bool) {
        self.incoming_count.set(self.incoming_count.get() + 1);
        if joins {
            self.queue.borrow_mut().push_back(transport);
        }

        if self.depth.get() == 0 {
            self.schedule();
        }
    }

    pub(crate) fn release(&self, count: usize) {
        self.incoming_count
            .set(self.incoming_count.get().saturating_sub(count));
    }

    pub(crate) fn process_read_batch(&self) {
        let count = self.incoming_count.get();

        if self.is_active.get() || count == 0 {
            return;
        }

        if count <= CYCLE_WORK {
            self.process();
        } else {
            self.schedule();
        }
    }

    pub(crate) fn enter_cycle(&self) -> CycleDepth<'_> {
        self.depth.set(self.depth.get() + 1);

        CycleDepth(self)
    }

    pub(crate) fn requeue(&self, transport: TransportId) {
        self.queue.borrow_mut().push_back(transport);
    }

    fn exit_cycle(&self) {
        let depth = self.depth.get() - 1;

        self.depth.set(depth);
        if depth == 0 && !self.is_active.get() && self.incoming_count.get() > 0 {
            self.schedule();
        }
    }

    fn schedule(&self) {
        if self.has_pending_cycle.get() {
            return;
        }

        let front = self.queue.borrow().front().copied();
        let Some(transport) = front.and_then(|front| self.find_transport(front)) else {
            return;
        };

        self.has_pending_cycle.set(true);

        let this = self.downgrade();

        transport.defer(Box::new(move || {
            if let Some(hub) = this.upgrade() {
                hub.has_pending_cycle.set(false);
                hub.process();
            }
        }));
    }

    fn process(&self) {
        if self.is_active.replace(true) {
            return;
        }

        let _depth = self.enter_cycle();
        let _activity = Activity(self);

        let mut start_time = None;
        let mut completed_items = 0;
        let mut current: Option<(TransportId, Rc<dyn ScheduleTarget>)> = None;

        loop {
            let next = self.queue.borrow_mut().pop_front();
            let Some(handle) = next else {
                break;
            };
            let transport = match &current {
                Some((current_handle, transport)) if *current_handle == handle => {
                    Rc::clone(transport)
                }
                _ => {
                    let Some(transport) = self.find_transport(handle) else {
                        continue;
                    };

                    current = Some((handle, Rc::clone(&transport)));

                    transport
                }
            };
            let start_time = *start_time.get_or_insert_with(|| transport.current_time());
            let ProcessResult { count, has_next } =
                transport.process_next(TURN.min(CYCLE_WORK - completed_items));

            self.release(count);
            if has_next {
                self.queue.borrow_mut().push_back(handle);
            }

            let previous_count = completed_items;

            completed_items += count;
            if completed_items >= CYCLE_WORK
                || (completed_items / CLOCK_EVERY > previous_count / CLOCK_EVERY
                    && transport.current_time().saturating_sub(start_time) >= CYCLE_TIME)
            {
                break;
            }
        }
    }
}

#[must_use]
pub(crate) struct CycleDepth<'h>(&'h HubState);

impl Drop for CycleDepth<'_> {
    fn drop(&mut self) {
        self.0.exit_cycle();
    }
}

struct Activity<'h>(&'h HubState);

impl Drop for Activity<'_> {
    fn drop(&mut self) {
        let hub = self.0;

        hub.is_active.set(false);
        if hub.incoming_count.get() > 0 {
            hub.schedule();
        }
    }
}
