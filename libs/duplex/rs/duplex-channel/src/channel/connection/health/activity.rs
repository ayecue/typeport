use duplex_core::HealthCheck;

use super::Health;

pub(in crate::channel::connection) struct ActivityTracker {
    health_check: Option<HealthCheck>,
    missed_checks: usize,
    activity_since_check: bool,
}

impl ActivityTracker {
    pub(in crate::channel::connection) fn new(health_check: Option<HealthCheck>) -> Self {
        Self {
            health_check,
            missed_checks: 0,
            activity_since_check: false,
        }
    }

    pub(in crate::channel::connection) fn health_check(&self) -> Option<HealthCheck> {
        self.health_check
    }

    pub(in crate::channel::connection) fn has_missed_checks(&self) -> bool {
        self.missed_checks > 0
    }

    pub(in crate::channel::connection) fn mark_activity(&mut self) {
        self.activity_since_check = true;
    }

    pub(in crate::channel::connection) fn record_activity(&mut self) {
        self.missed_checks = 0;
        self.activity_since_check = true;
    }

    pub(in crate::channel::connection) fn reset(&mut self) {
        self.missed_checks = 0;
        self.activity_since_check = false;
    }

    pub(in crate::channel::connection) fn take_activity(&mut self) -> bool {
        std::mem::take(&mut self.activity_since_check)
    }

    pub(in crate::channel::connection) fn increment_missed_checks(&mut self) -> usize {
        self.missed_checks += 1;

        self.missed_checks
    }

    pub(in crate::channel::connection) fn resolve_health(&self, is_active: bool) -> Health {
        match self.health_check {
            Some(health_check)
                if is_active && self.missed_checks > health_check.unhealthy_threshold =>
            {
                Health::Unhealthy
            }
            _ => Health::Healthy,
        }
    }
}
