use duplex_scheduler::Clock;
use typecast_binary::BinaryWriter;

use super::TransportWriter;
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::lifecycle::{Teardown, TransportSecurity};
use crate::output::FlushScheduleTarget;
use crate::output::ordered::{NextBatch, OrderedPass};

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn begin_prompt_flush(&self) -> bool {
        self.flush.begin_prompt()
    }

    pub(crate) fn request_deferred_flush(&self) -> bool {
        self.flush.request_deferred_flush()
    }

    pub(crate) fn finish_deferred_flush(&self) -> bool {
        self.flush.finish_deferred_flush()
    }

    pub(crate) fn flush_output(
        &self,
        ordered: bool,
        driver: &D,
        endpoints: &EndpointTable,
        security: &TransportSecurity,
        events: &impl FlushScheduleTarget,
        teardown: &mut Teardown,
    ) {
        self.flush.clear_flush_request();
        if !security.can_send() {
            return;
        }

        if !self.can_submit(driver, events.has_ended()) {
            if self.delivery.is_registered() {
                events.schedule_delivery(true);
            }

            return;
        }

        let mut pass = std::mem::take(&mut *self.pass.borrow_mut());
        let registered = self.delivery.is_registered();
        let mut planned = false;
        let mut submitted = false;

        while self.can_submit(driver, events.has_ended()) {
            let mut batch = BinaryWriter::from_vec(self.batches.take(0));
            let selection = if registered && !planned && !ordered {
                self.storage.borrow_mut().flush_ready_streams();

                let can_select = pass.can_select(&self.storage.borrow());

                self.delivery.select(
                    driver.scheduler().now(),
                    self.driver_bytes(driver),
                    can_select,
                    pass.target_bytes(),
                    |route| self.storage.borrow().progress(route),
                )
            } else {
                None
            };

            if events.has_ended() {
                return;
            }

            pass.set_capacity(
                driver
                    .record_capacity()
                    .map(|limit| security.batch_capacity(limit)),
            );

            let next_batch = {
                let mut storage = self.storage.borrow_mut();

                if let Some(delivery) = selection {
                    pass.commit_delivery(&mut storage, delivery, &mut batch)
                } else {
                    if !planned {
                        pass.begin(&mut storage);
                        planned = true;
                    }

                    pass.take_next(&mut storage, &mut batch)
                }
            };

            match next_batch {
                NextBatch::Ready { start } => {
                    let Some(record) =
                        security.seal_outbound(&self.batches, batch.into_bytes(), start)
                    else {
                        events.finish(ErrorCode::Insecure, Some(crate::FailureCategory::Security));

                        return;
                    };

                    if events.has_ended() {
                        return;
                    }

                    self.submit(
                        driver,
                        record,
                        endpoints,
                        |reason| events.finish(reason, None),
                        teardown,
                    );
                    submitted = true;
                    if events.has_ended() {
                        return;
                    }

                    if !planned {
                        break;
                    }
                }
                NextBatch::WaitForCapacity => {
                    self.batches.release(batch.into_bytes());
                    self.capacity
                        .await_record(driver, events.create_capacity_retry());
                    break;
                }
                NextBatch::Failure => {
                    self.batches.release(batch.into_bytes());
                    events.finish(ErrorCode::Overload, None);

                    return;
                }
                NextBatch::Complete => {
                    self.batches.release(batch.into_bytes());
                    break;
                }
            }
        }

        {
            let mut storage = self.storage.borrow_mut();

            OrderedPass::end(&mut storage);
            self.flush
                .update_threshold(pass.flush_threshold(storage.pending_bytes()));
        }

        *self.pass.borrow_mut() = pass;
        if registered {
            teardown.run(|| events.schedule_delivery(ordered || submitted));
            teardown.run(|| self.drains.wake_all());
        }

        if self.capacity.is_capacity_requested()
            && self.capacity.reservation().map_or_else(
                || self.has_capacity(self.driver_bytes(driver)),
                |(_, bytes)| {
                    let queued_bytes = self.driver_bytes(driver);

                    self.storage.borrow().can_forward(queued_bytes, bytes)
                },
            )
        {
            events.defer_capacity();
        }

        if self.can_submit(driver, events.has_ended()) && !self.storage.borrow().is_empty() {
            events.defer_flush();
        }
    }
}
