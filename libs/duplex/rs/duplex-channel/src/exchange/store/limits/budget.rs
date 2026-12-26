#[derive(Default)]
pub(in crate::exchange::store) struct InputBudget {
    incoming_count: usize,
    slots_in_use: usize,
}

impl InputBudget {
    pub(in crate::exchange::store) fn has_capacity(&self, incoming_limit: usize) -> bool {
        self.slots_in_use < incoming_limit
    }

    pub(in crate::exchange::store) fn reserve_request_slot(&mut self) {
        self.incoming_count += 1;
        self.slots_in_use += 1;
    }

    pub(in crate::exchange::store) fn begin_request(&mut self) {
        self.incoming_count -= 1;
    }

    pub(in crate::exchange::store) fn cancel_ready_request(&mut self) {
        self.incoming_count -= 1;
    }

    pub(in crate::exchange::store) fn reserve_notification_slot(&mut self) {
        self.slots_in_use += 1;
    }

    // Cancellation can remove the exchange before its work item exits the transport.
    pub(in crate::exchange::store) fn release_input_slot(&mut self) {
        self.slots_in_use -= 1;
    }

    pub(in crate::exchange::store) fn active_response_count(&self, inbound_total: usize) -> usize {
        inbound_total - self.incoming_count
    }

    pub(in crate::exchange::store) fn clear_ready(&mut self) {
        self.incoming_count = 0;
    }
}
