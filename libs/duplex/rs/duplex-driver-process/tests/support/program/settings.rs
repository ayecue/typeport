use std::time::Duration;

use duplex_core::{ChannelOptions, HealthCheck, HealthCheckSetting};
use duplex_driver_process::PanicPolicy;

/// `WORK_PANIC=continue`, `WORK_HEALTH_CHECK=<milliseconds>`, and `WORK_STDOUT=shared` configure the test worker.
#[derive(Clone, Copy)]
pub struct Settings {
    pub panic_policy: PanicPolicy,
    pub health_check_interval: Option<Duration>,
    pub is_stdout_for_transport: bool,
}

impl Settings {
    pub fn read() -> Self {
        let variable = |name| std::env::var(name).ok();

        Self {
            panic_policy: match variable("WORK_PANIC").as_deref() {
                Some("continue") => PanicPolicy::Continue,
                _ => PanicPolicy::default(),
            },
            health_check_interval: variable("WORK_HEALTH_CHECK").map(|interval| {
                Duration::from_millis(interval.parse().expect("an interval in milliseconds"))
            }),
            is_stdout_for_transport: variable("WORK_STDOUT").as_deref() != Some("shared"),
        }
    }

    pub fn channel_options(self) -> ChannelOptions {
        ChannelOptions {
            health_check: self.health_check_interval.map(|interval| {
                HealthCheckSetting::On(HealthCheck {
                    interval,
                    unhealthy_threshold: 1,
                    close_threshold: 3,
                })
            }),
            ..ChannelOptions::default()
        }
    }
}
