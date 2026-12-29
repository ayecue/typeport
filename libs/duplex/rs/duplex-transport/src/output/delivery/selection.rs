use std::time::Duration;

use duplex_strategy::Bundle;

use super::DeliverySchedule;
use super::checkout::Checkout;
use crate::driver::Driver;
use crate::frame::Route;
use crate::output::ordered::MAX_BUFFERED_BYTES;

pub(in crate::output) struct DeliverySelection {
    pub(in crate::output) route: Route,
    pub(in crate::output) bundle: Bundle,
    pub(in crate::output) frames: Vec<Box<[u8]>>,
}

impl<D: Driver> DeliverySchedule<D> {
    pub(in crate::output) fn select(
        &self,
        now: Duration,
        queued_bytes: usize,
        can_select: bool,
        budget: usize,
        progress: impl Fn(Route) -> (u64, usize, bool),
    ) -> Option<DeliverySelection> {
        let mut checkout = Checkout::begin(self)?;

        checkout.advance_all(now);
        checkout.drain_pending_releases();
        if checkout.is_aborted() || queued_bytes >= MAX_BUFFERED_BYTES || !can_select {
            return None;
        }

        let count = checkout.registry().strategy_count();

        if count == 0 {
            return None;
        }

        let start = checkout.registry().cursor();

        for offset in 0..count {
            if checkout.is_aborted() {
                return None;
            }

            checkout.drain_pending_releases();
            if checkout.is_aborted() {
                return None;
            }

            let owner = (start + offset) % count;

            if let Some(selection) = checkout
                .registry_mut()
                .select_owner(owner, budget, &progress)
            {
                if checkout.is_route_retired(selection.route) {
                    return None;
                }

                checkout.registry_mut().set_cursor((owner + 1) % count);

                return Some(selection);
            }
        }

        None
    }
}
