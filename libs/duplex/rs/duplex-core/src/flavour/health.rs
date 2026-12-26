use super::HealthCheck;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthCheckSetting {
    Off,
    On(HealthCheck),
}
