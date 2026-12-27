use duplex_scheduler::Scheduler;

use crate::driver::Driver;
use crate::lifecycle::Teardown;
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn request_prompt_flush(&self) {
        if self.writer.begin_prompt_flush() {
            self.flush_output(true);
        }
    }

    pub(crate) fn flush(&self) {
        self.flush_output(false);
    }

    fn flush_output(&self, ordered: bool) {
        if self.reason().is_some() || !self.permits_output() {
            return;
        }

        if self.writer.is_encoding() {
            self.defer_flush();

            return;
        }

        let mut teardown = Teardown::default();
        let mut later = Teardown::default();

        later.run(|| {
            self.writer.flush_output(
                ordered,
                &self.driver,
                &self.endpoints,
                &self.security,
                self,
                &mut teardown,
            );
        });
        // A submission panic takes precedence over a later panic in the same flush.
        teardown.absorb(later);
        teardown.finish();
    }

    pub(crate) fn flush_all(&self) {
        if self.reason().is_some() || !self.permits_output() {
            return;
        }

        if self.writer.is_encoding() {
            self.defer_flush();

            return;
        }

        while self.reason().is_none()
            && self.security.can_send()
            && self
                .writer
                .can_submit(&self.driver, self.reason().is_some())
            && !self.writer.is_empty()
        {
            self.flush();
        }
    }

    #[inline]
    pub(in crate::state::output) fn defer_flush(&self) {
        if self.writer.request_deferred_flush() {
            self.schedule_flush();
        }
    }

    #[inline(never)]
    fn schedule_flush(&self) {
        let this = self.downgrade();

        self.driver.scheduler().defer(Box::new(move || {
            if let Some(state) = this.upgrade()
                && state.writer.finish_deferred_flush()
            {
                state.flush();
            }
        }));
    }
}
