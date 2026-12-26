use std::rc::Rc;
use std::time::Duration;

use super::CycleDepth;
use super::activity::Activity;
use crate::hub::{HubState, ProcessResult, ScheduleTarget};
use crate::keys::TransportId;

pub(in crate::hub) const CYCLE_WORK: usize = 1024;
const CYCLE_TIME: Duration = Duration::from_millis(1);
const TURN: usize = 16;

pub(in crate::hub) struct Cycle;

impl Cycle {
    pub(in crate::hub) fn run(hub: &HubState) {
        if !hub.try_begin_activity() {
            return;
        }

        let _depth = CycleDepth::enter(hub);
        let _activity = Activity::new(hub);

        let mut time_budget = CYCLE_TIME;
        let mut completed_items = 0;
        let mut current: Option<(TransportId, Rc<dyn ScheduleTarget>)> = None;

        while let Some(handle) = hub.pop_queued_transport() {
            let transport = match &current {
                Some((current_handle, transport)) if *current_handle == handle => {
                    Rc::clone(transport)
                }
                _ => {
                    let Some(transport) = hub.find_transport(handle) else {
                        continue;
                    };

                    current = Some((handle, Rc::clone(&transport)));

                    transport
                }
            };
            // Compare elapsed durations: scheduler clocks can have different origins.
            let ProcessResult {
                count,
                has_next,
                elapsed,
            } = transport.process_next(TURN.min(CYCLE_WORK - completed_items), time_budget);

            hub.release(count);
            if has_next {
                hub.push_queued_transport(handle);
            }

            completed_items += count;
            time_budget = time_budget.saturating_sub(elapsed);
            if completed_items >= CYCLE_WORK || time_budget.is_zero() {
                break;
            }
        }
    }
}
