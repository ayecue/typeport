use super::DispatchQueue;
use crate::hub::HubState;
use crate::keys::TransportId;

const PAUSE_ABOVE: usize = 4096;
pub(super) const RESUME_BELOW: usize = 1024;

impl DispatchQueue {
    pub(crate) fn is_waiting_for_capacity(&self) -> bool {
        self.waiting_for_capacity.get()
    }

    pub(super) fn check_pressure(
        &self,
        queue_len: usize,
        hub: &HubState,
        slot: TransportId,
        pause_reads: &mut impl FnMut(),
    ) {
        if queue_len > PAUSE_ABOVE && !self.reads_paused.replace(true) {
            pause_reads();
            self.resume(hub, slot);
        }
    }

    pub(crate) fn resume(&self, hub: &HubState, slot: TransportId) {
        if self.waiting_for_capacity.replace(false) {
            hub.requeue(slot);
        }
    }
}
