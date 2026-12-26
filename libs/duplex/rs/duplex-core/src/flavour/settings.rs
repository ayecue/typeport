use std::time::Duration;

use super::HealthCheckSetting;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportFlavour {
    pub transport_name: &'static str,
    pub health_check: Option<HealthCheckSetting>,
    pub stream_window: Option<u32>,
    pub timeout: Option<Duration>,
    pub max_message: Option<u32>,
}
