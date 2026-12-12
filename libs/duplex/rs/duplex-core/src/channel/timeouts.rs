use std::rc::Weak;
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler};

use super::message::{Message, OutputHandle};
use super::state::ChannelState;
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::protocol::Peer;

impl<P: Peer, D: Driver> ChannelState<P, D> {
    pub(super) fn refresh_deadline_of(&self, message: &mut Message) {
        let Some(timeout) = self.find_timeout(message.type_id) else {
            return;
        };

        if let Some(now) = self.current_time() {
            message.set_deadline(now + timeout);
        }
    }

    pub(super) fn find_timeout(&self, type_id: u32) -> Option<Duration> {
        <P::Remote as Peer>::TIMEOUTS
            .get(type_id as usize)
            .copied()
            .flatten()
            .or(self.settings.timeout)
    }

    pub(super) fn schedule_deadline(&self, at: Duration) {
        if self
            .deadline
            .borrow()
            .as_ref()
            .is_some_and(|(due_at, _)| *due_at <= at)
        {
            return;
        }

        let Some(transport) = self.transport.upgrade() else {
            return;
        };
        let driver = transport.driver();
        let this = Weak::clone(&self.this);
        let timer = driver.scheduler().schedule_timeout(
            at.saturating_sub(driver.scheduler().now()),
            Box::new(move || {
                if let Some(channel) = this.upgrade() {
                    channel.handle_deadline();
                }
            }),
        );

        self.deadline.replace(Some((at, timer)));
    }

    fn handle_deadline(&self) {
        self.deadline.take();

        let Some(now) = self.current_time() else {
            return;
        };
        let due = self.messages.borrow().collect_due(now);

        for id in due {
            let waits = {
                let mut messages = self.messages.borrow_mut();
                let Some(message) = messages.get_mut(id) else {
                    continue;
                };
                let waits = message
                    .streams
                    .as_ref()
                    .and_then(|streams| streams.output.as_ref())
                    .is_some_and(OutputHandle::awaits_credit);

                if waits && let Some(timeout) = self.find_timeout(message.type_id) {
                    message.set_deadline(now + timeout);
                }

                waits
            };

            if !waits {
                self.reject_inbound(id, ErrorCode::Timeout);
            }
        }

        let next = self.messages.borrow().next_deadline();

        if let Some(next) = next {
            self.schedule_deadline(next);
        }
    }
}
