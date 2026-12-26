use std::time::Duration;

use duplex_core::{HealthCheck, HealthCheckSetting, TransportFlavour};
use duplex_transport::Bundle;

use super::{Limits, ValidationSettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelSettings {
    pub(crate) health_check: Option<HealthCheck>,
    pub(crate) window: u32,
    pub(crate) bundle: Bundle,
    pub(crate) limits: Limits,
    pub(crate) timeout: Option<Duration>,
    pub(crate) max_message: usize,
    pub(crate) validation: ValidationSettings,
}

impl ChannelSettings {
    pub(crate) fn new(
        options: &ChannelOptions,
        validation: ValidationSettings,
        flavours: &[TransportFlavour],
        transport: &str,
        window: u32,
    ) -> Self {
        let flavour = flavours
            .iter()
            .find(|flavour| flavour.transport_name == transport);
        let health_check = match options
            .health_check
            .or_else(|| flavour.and_then(|flavour| flavour.health_check))
        {
            Some(HealthCheckSetting::Off) => None,
            Some(HealthCheckSetting::On(health_check)) => Some(health_check),
            None => Some(HealthCheck::DEFAULT),
        };

        Self {
            health_check,
            window: options
                .stream_window
                .or_else(|| flavour.and_then(|flavour| flavour.stream_window))
                .unwrap_or(window),
            bundle: options.bundle,
            limits: options.limits,
            timeout: flavour.and_then(|flavour| flavour.timeout),
            max_message: options
                .max_message
                .or_else(|| flavour.and_then(|flavour| flavour.max_message))
                .unwrap_or(DEFAULT_MAX_MESSAGE) as usize,
            validation,
        }
    }
}

pub const DEFAULT_MAX_MESSAGE: u32 = 64 << 20;

#[derive(Debug, Clone, Default)]
pub struct ChannelOptions {
    pub health_check: Option<HealthCheckSetting>,
    pub bundle: Bundle,
    pub limits: Limits,
    pub stream_window: Option<u32>,
    pub max_message: Option<u32>,
    /// Disables the checks of sent values. A provider still checks what it receives.
    pub skip_validation: bool,
    pub observer: Option<std::sync::Arc<dyn crate::ChannelObserverFactory>>,
}

impl ChannelOptions {
    #[must_use]
    pub fn with_observer(mut self, factory: impl crate::ChannelObserverFactory) -> Self {
        self.observer = Some(std::sync::Arc::new(factory));

        self
    }

    #[must_use]
    pub fn without_health_checks() -> Self {
        Self {
            health_check: Some(HealthCheckSetting::Off),
            ..Self::default()
        }
    }
}

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
