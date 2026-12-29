use std::cell::RefCell;
use std::rc::Rc;

use super::WriteCapacity;
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::lifecycle::Teardown;
use crate::output::CapacitySchedule;
use crate::output::ordered::OrderedStorage;

impl<D: Driver> WriteCapacity<D> {
    pub(in crate::output) fn notify_capacity(
        &self,
        storage: &RefCell<OrderedStorage>,
        endpoints: &EndpointTable,
        schedule: &impl CapacitySchedule,
    ) {
        if !self.wakeup.is_requested() || self.grants.is_granted() {
            return;
        }

        let all_endpoints = endpoints.collect_endpoints();

        if let Some((id, bytes)) = self.occupancy.reservation() {
            let queued_bytes = schedule.driver_bytes();

            if !storage.borrow().can_forward(queued_bytes, bytes) {
                schedule.request_capacity();

                return;
            }

            self.occupancy.clear_reservation();
            if let Some(owner) = endpoints.endpoint(id)
                && let Some(index) = all_endpoints
                    .iter()
                    .position(|endpoint| Rc::ptr_eq(endpoint, &owner))
            {
                self.grants.set_next_endpoint(index);
            }
        }

        if !self.has_capacity(storage, schedule.driver_bytes()) {
            schedule.request_capacity();

            return;
        }

        self.wakeup.finish_request(&self.grants);

        let start = self.grants.next_endpoint();
        let mut teardown = Teardown::default();
        let mut later = Teardown::default();

        later.run(|| {
            for offset in 0..all_endpoints.len() {
                if !self.has_capacity(storage, schedule.driver_bytes()) {
                    schedule.request_capacity();
                    break;
                }

                let index = (start + offset) % all_endpoints.len();

                self.grants.run_turn(index, || {
                    teardown.run(|| all_endpoints[index].resume_writes());
                });
            }

            teardown.run(|| schedule.resume_dispatch());
            if self.wakeup.is_requested() {
                teardown.run(|| schedule.refresh_capacity());

                let queued_bytes = schedule.driver_bytes();

                if self.has_capacity(storage, queued_bytes)
                    && self.has_waiting_writers(endpoints, None, storage, || queued_bytes)
                {
                    schedule.defer_capacity();
                }
            }
        });
        // A panic of an endpoint precedes any panic that escaped the remaining steps.
        teardown.absorb(later);
        teardown.run(|| drop(all_endpoints));
        teardown.finish();
    }
}
