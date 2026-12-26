use typecast_stream::OutboundRecord;

use super::RecordSubmission;
use super::record::State;
use crate::definition::ErrorCode;
use crate::driver::{CompletionMode, Driver, Submission};
use crate::lifecycle::Teardown;

impl RecordSubmission {
    pub(in crate::output) fn can_submit<D: Driver>(&self, driver: &D, has_ended: bool) -> bool {
        !self.is_in_flight() && !has_ended && driver.is_writable()
    }

    pub(in crate::output) fn submit<D: Driver>(
        &self,
        driver: &D,
        record: OutboundRecord,
        on_complete: impl FnOnce(&mut Teardown),
        on_fail: impl FnOnce(ErrorCode),
        teardown: &mut Teardown,
        observer: Option<&dyn crate::TransportObserver>,
    ) {
        let Some(sequence) = self.sequence.get().checked_add(1) else {
            teardown.run(|| on_fail(ErrorCode::ConnectionLoss));

            return;
        };

        self.sequence.set(sequence);
        self.state.set(State::Submitting);

        if let Some(observer) = observer {
            observer.publish(crate::TransportFact::Submitted(record.len()));
        }

        let mut result = None;

        teardown.run(|| result = Some(driver.submit(record, sequence)));

        // A synchronous disconnect clears the submission before the driver returns.
        if self.state.get() != State::Submitting {
            return;
        }

        match (D::COMPLETION, result) {
            (CompletionMode::Tracked, Some(Submission::Complete)) => {
                self.state.set(State::Idle);
                on_complete(teardown);
            }
            (CompletionMode::Tracked, Some(Submission::Pending)) => self.state.set(State::Pending),
            (CompletionMode::Untracked, Some(Submission::Untracked)) => self.state.set(State::Idle),
            (_, Some(Submission::Failed(reason))) => teardown.run(|| on_fail(reason)),
            // A driver that panicked may have written part of the record, so it cannot be retried.
            _ => teardown.run(|| on_fail(ErrorCode::ConnectionLoss)),
        }
    }
}
