use std::cell::Cell;

use super::FramePermit;
use crate::keys::EndpointId;

#[derive(Default)]
pub(in crate::output::capacity) struct Occupancy {
    transcoding: Cell<bool>,
    reservation: Cell<Option<(EndpointId, usize)>>,
}

impl Occupancy {
    pub(in crate::output::capacity) fn is_occupied(&self) -> bool {
        self.transcoding.get() | self.reservation.get().is_some()
    }

    pub(in crate::output::capacity) fn reserve_frame(&self) -> FramePermit<'_> {
        FramePermit::new(&self.transcoding)
    }

    pub(in crate::output::capacity) fn reservation(&self) -> Option<(EndpointId, usize)> {
        self.reservation.get()
    }

    pub(in crate::output::capacity) fn reserve(&self, endpoint: EndpointId, size: usize) {
        self.reservation.set(Some((endpoint, size)));
    }

    pub(in crate::output::capacity) fn clear_reservation(&self) {
        self.reservation.take();
    }

    pub(in crate::output::capacity) fn release_reservation(&self, endpoint: EndpointId) -> bool {
        if self
            .reservation
            .get()
            .is_some_and(|(owner, _)| owner == endpoint)
        {
            self.reservation.take();

            return true;
        }

        false
    }
}
