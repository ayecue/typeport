use std::rc::Rc;
use std::time::Duration;

use duplex_scheduler::Clock;

use super::DispatchQueue;
use super::pressure::RESUME_BELOW;
use crate::dispatch::turn::Turn;
use crate::dispatch::{DispatchDecision, DispatchSource};
use crate::endpoint::{Endpoint, EndpointTable};
use crate::hub::{HubState, ProcessResult};
use crate::keys::{EndpointId, TransportId};

impl DispatchQueue {
    pub(crate) fn process_next(
        &self,
        source: &impl DispatchSource,
        endpoints: &EndpointTable,
        hub: &HubState,
        slot: TransportId,
        limit: usize,
        budget: Duration,
    ) -> ProcessResult {
        let mut turn = Turn::new(self, hub, slot);
        let mut current: Option<(EndpointId, Option<Rc<dyn Endpoint>>)> = None;
        let clock = source.clock();
        let start = clock.now();
        let mut elapsed = Duration::ZERO;

        while turn.count() < limit {
            let next = self.queue.borrow_mut().pop_front();
            let Some((endpoint, work)) = next else {
                break;
            };

            if current
                .as_ref()
                .is_none_or(|(current_id, _)| *current_id != endpoint)
            {
                current = Some((endpoint, endpoints.endpoint(endpoint)));
            }

            if let Some((_, Some(resolved_endpoint))) = &current {
                let decision = if work.needs_capacity() && !source.has_capacity() {
                    resolved_endpoint.prepare_dispatch(&work, self.reads_paused.get())
                } else {
                    DispatchDecision::Proceed
                };

                match decision {
                    DispatchDecision::Wait => {
                        self.queue.borrow_mut().push_front((endpoint, work));
                        self.waiting_for_capacity.set(true);
                        source.request_capacity();
                        break;
                    }
                    DispatchDecision::Reject => {
                        turn.record();
                        resolved_endpoint.reject(work);
                    }
                    DispatchDecision::Proceed => {
                        turn.record();
                        resolved_endpoint.process(work);
                    }
                }
            } else {
                turn.record();
            }

            if hub.incoming_count() <= turn.count()
                || (self.reads_paused.get() && self.queue.borrow().len() < RESUME_BELOW)
            {
                break;
            }

            elapsed = clock.now().saturating_sub(start);
            if elapsed >= budget {
                break;
            }
        }

        let count = turn.finish();
        let queue_len = self.queue.borrow().len();

        if queue_len < RESUME_BELOW && self.reads_paused.replace(false) {
            source.resume_reads();
        }

        let has_next = queue_len > 0;

        self.in_hub_queue.set(has_next);

        ProcessResult {
            count,
            has_next: has_next && !self.waiting_for_capacity.get(),
            elapsed,
        }
    }
}
