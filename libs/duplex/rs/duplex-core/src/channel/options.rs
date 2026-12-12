use std::time::Duration;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChannelOptions {
    pub health_check: Option<HealthCheckSetting>,
    pub bundle: Bundle,
    pub limits: Limits,
    pub stream_window: Option<u32>,
    pub max_message: Option<u32>,
    pub skip_validation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub queued_items: usize,
    pub pending_items: usize,
    pub active_responses: usize,
    pub incoming_items: usize,
}

impl Limits {
    pub const DEFAULT: Self = Self {
        queued_items: 2048,
        pending_items: 16_384,
        active_responses: 8192,
        incoming_items: 16_384,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Bundle {
    #[default]
    Common,
    Key(u32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SendOptions {
    pub bundle: Option<Bundle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthCheckSetting {
    Off,
    On(HealthCheck),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportFlavour {
    pub transport_name: &'static str,
    pub health_check: Option<HealthCheckSetting>,
    pub stream_window: Option<u32>,
    pub timeout: Option<Duration>,
    pub max_message: Option<u32>,
}

pub const DEFAULT_STREAM_WINDOW: u32 = 4096;

pub const DEFAULT_MAX_MESSAGE: u32 = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthCheck {
    pub interval: Duration,
    pub unhealthy_threshold: usize,
    pub close_threshold: usize,
}

impl ChannelOptions {
    #[must_use]
    pub fn without_health_checks() -> Self {
        Self {
            health_check: Some(HealthCheckSetting::Off),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelSettings {
    pub(crate) health_check: Option<HealthCheck>,
    pub(crate) window: u32,
    pub(crate) bundle: Bundle,
    pub(crate) limits: Limits,
    pub(crate) timeout: Option<Duration>,
    pub(crate) max_message: usize,
    pub(crate) validates: bool,
}

impl ChannelSettings {
    pub(crate) fn new(
        options: &ChannelOptions,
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
            validates: !options.skip_validation,
        }
    }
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

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
