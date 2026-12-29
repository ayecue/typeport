use duplex_scheduler::Scheduler;
use duplex_transport::Driver;
use duplex_transport::endpoint::EndpointTransport;

use super::SessionLifecycle;

impl<D: Driver> SessionLifecycle<D> {
    pub(in crate::channel) fn start_health_checks(
        &self,
        transport: &EndpointTransport<D>,
        on_check: impl Fn() + 'static,
    ) {
        if let Some(health_check) = self.health_check {
            let timer = transport
                .scheduler()
                .schedule_interval(health_check.interval, Box::new(on_check));

            if self.close_reason().is_none() {
                self.health_checks.replace(Some(timer));
            }
        }
    }

    pub(in crate::channel) fn stop_health_checks(&self) {
        self.health_checks.take();
    }
}
