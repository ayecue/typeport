use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthCheck {
    pub interval: Duration,
    pub unhealthy_threshold: usize,
    pub close_threshold: usize,
}

impl HealthCheck {
    pub const DEFAULT: Self = Self {
        interval: Duration::from_secs(5),
        unhealthy_threshold: 2,
        close_threshold: 3,
    };
}

impl Default for HealthCheck {
    fn default() -> Self {
        Self::DEFAULT
    }
}
