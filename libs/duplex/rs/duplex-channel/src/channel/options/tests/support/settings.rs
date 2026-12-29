use std::time::Duration;

use duplex_core::{HealthCheck, HealthCheckSetting, TransportFlavour};

use crate::channel::ValidationSettings;

pub struct OptionFixtures;

impl OptionFixtures {
    pub const FLAVOURS: &[TransportFlavour] = &[
        TransportFlavour {
            transport_name: "stdio",
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                interval: Duration::from_secs(1),
                ..HealthCheck::DEFAULT
            })),
            stream_window: None,
            timeout: None,
            max_message: None,
        },
        TransportFlavour {
            transport_name: "port",
            health_check: Some(HealthCheckSetting::Off),
            stream_window: None,
            timeout: None,
            max_message: None,
        },
        TransportFlavour {
            transport_name: "worker",
            health_check: None,
            stream_window: Some(64),
            timeout: Some(Duration::from_secs(2)),
            max_message: Some(1024),
        },
    ];
    pub const VALIDATION: ValidationSettings = ValidationSettings {
        input: true,
        output: true,
        output_limit: true,
    };
}
