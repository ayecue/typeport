use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use duplex_scheduler::Clock;

use super::{Endpoint, TransportState};
use crate::driver::Driver;
use crate::hub::ProcessResult;
use crate::keys::{EndpointId, Work};

const PAUSE_ABOVE: usize = 4096;
const RESUME_BELOW: usize = 1024;

enum BacklogEntry {
    Mark(EndpointId),
    Work(EndpointId, Work),
}

#[derive(Default)]
pub(super) struct WorkQueue {
    queue: RefCell<VecDeque<(EndpointId, Work)>>,
    backlog: RefCell<VecDeque<BacklogEntry>>,
    active_fragment_owner: Cell<Option<EndpointId>>,
    in_hub_queue: Cell<bool>,
    in_pause: Cell<bool>,
}

impl<D: Driver> TransportState<D> {
    pub(crate) fn has_queued_work(&self) -> bool {
        !self.work_queue.queue.borrow().is_empty() || !self.work_queue.backlog.borrow().is_empty()
    }

    /// Queues the work enqueued from now on behind the notification whose first fragment the endpoint
    /// received, until `remove_fragment_mark`.
    pub(crate) fn add_fragment_mark(&self, endpoint: EndpointId) {
        self.work_queue
            .backlog
            .borrow_mut()
            .push_back(BacklogEntry::Mark(endpoint));
    }

    pub(crate) fn fill_fragment_mark(&self, endpoint: EndpointId) {
        self.work_queue.active_fragment_owner.set(Some(endpoint));
    }

    pub(crate) fn remove_fragment_mark(&self, endpoint: EndpointId) {
        if self.work_queue.active_fragment_owner.get() == Some(endpoint) {
            self.work_queue.active_fragment_owner.set(None);
        }
        let ready_entries: Vec<_> = {
            let mut backlog = self.work_queue.backlog.borrow_mut();
            let Some(index) = backlog
                .iter()
                .position(|entry| Self::is_mark_of(entry, endpoint))
            else {
                return;
            };

            backlog.remove(index);

            let count = backlog
                .iter()
                .position(|entry| matches!(entry, BacklogEntry::Mark(_)))
                .unwrap_or(backlog.len());

            backlog.drain(..count).collect()
        };

        for entry in ready_entries {
            if let BacklogEntry::Work(endpoint, work) = entry {
                self.push_work(endpoint, work);
            }
        }
    }

    pub(crate) fn enqueue(&self, endpoint: EndpointId, work: Work) {
        {
            let mut backlog = self.work_queue.backlog.borrow_mut();

            if !backlog.is_empty() {
                // Only the reassembled notification belongs at the position of its first fragment.
                let entry = BacklogEntry::Work(endpoint, work);
                if self.work_queue.active_fragment_owner.get() == Some(endpoint)
                    && let Some(index) = backlog
                        .iter()
                        .position(|item| Self::is_mark_of(item, endpoint))
                {
                    backlog.insert(index, entry);
                } else {
                    backlog.push_back(entry);
                }

                return;
            }
        }

        self.push_work(endpoint, work);
    }

    fn is_mark_of(entry: &BacklogEntry, endpoint: EndpointId) -> bool {
        matches!(entry, BacklogEntry::Mark(owner) if *owner == endpoint)
    }

    fn push_work(&self, endpoint: EndpointId, work: Work) {
        let queue_len = {
            let mut queue = self.work_queue.queue.borrow_mut();

            queue.push_back((endpoint, work));

            queue.len()
        };

        if queue_len > PAUSE_ABOVE && !self.work_queue.in_pause.replace(true) {
            self.driver.pause();
        }

        let joins = !self.work_queue.in_hub_queue.replace(true);

        self.hub.enqueue(self.slot(), joins);
    }

    pub(super) fn clear_work_queue(&self) {
        let count = std::mem::take(&mut *self.work_queue.queue.borrow_mut()).len();

        self.work_queue.backlog.borrow_mut().clear();
        self.work_queue.active_fragment_owner.set(None);

        self.hub.release(count);
    }

    pub(super) fn process_next(&self, limit: usize, budget: Duration) -> ProcessResult {
        let mut turn = Turn {
            transport: self,
            count: 0,
            is_complete: false,
        };
        let mut current: Option<(EndpointId, Option<Rc<dyn Endpoint>>)> = None;
        let clock = self.driver.scheduler();
        let start = clock.now();
        let mut elapsed = Duration::ZERO;

        while turn.count < limit {
            let next = self.work_queue.queue.borrow_mut().pop_front();
            let Some((endpoint, work)) = next else {
                break;
            };

            turn.count += 1;

            if current
                .as_ref()
                .is_none_or(|(current_id, _)| *current_id != endpoint)
            {
                current = Some((endpoint, self.resolve_endpoint(endpoint)));
            }

            if let Some((_, Some(resolved_endpoint))) = &current {
                resolved_endpoint.process(work);
            }
            if self.hub.incoming_count() <= turn.count {
                break;
            }
            elapsed = clock.now().saturating_sub(start);
            if elapsed >= budget {
                break;
            }
        }

        turn.is_complete = true;

        let queue_len = self.work_queue.queue.borrow().len();

        if queue_len < RESUME_BELOW && self.work_queue.in_pause.replace(false) {
            self.driver.resume();
        }

        let has_next = queue_len > 0;

        self.work_queue.in_hub_queue.set(has_next);

        ProcessResult {
            count: turn.count,
            has_next,
            elapsed,
        }
    }
}

struct Turn<'t, D: Driver> {
    transport: &'t TransportState<D>,
    count: usize,
    is_complete: bool,
}

impl<D: Driver> Drop for Turn<'_, D> {
    fn drop(&mut self) {
        if self.is_complete {
            return;
        }

        let transport = self.transport;
        let has_next = !transport.work_queue.queue.borrow().is_empty();

        transport.hub.release(self.count);
        transport.work_queue.in_hub_queue.set(has_next);
        if has_next {
            transport.hub.requeue(transport.slot());
        }
    }
}
