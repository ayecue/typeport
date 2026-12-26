#[path = "support/settings.rs"]
mod support;

use std::time::Duration;

use duplex_core::{HealthCheck, HealthCheckSetting};
use duplex_transport::DEFAULT_STREAM_WINDOW;
use support::OptionFixtures;

use super::{ChannelOptions, ChannelSettings, DEFAULT_MAX_MESSAGE};

#[test]
fn should_check_health_as_the_flavour_of_the_transport_says() {
    let checks = ["stdio", "port", "worker", "memory"].map(|transport| {
        ChannelSettings::new(
            &ChannelOptions::default(),
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            transport,
            DEFAULT_STREAM_WINDOW,
        )
        .health_check
    });

    assert_eq!(
        checks,
        [
            Some(HealthCheck {
                interval: Duration::from_secs(1),
                ..HealthCheck::DEFAULT
            }),
            None,
            Some(HealthCheck::DEFAULT),
            Some(HealthCheck::DEFAULT),
        ]
    );
}

#[test]
fn should_check_health_as_the_options_say_before_the_flavour() {
    let every_minute = HealthCheck {
        interval: Duration::from_secs(60),
        ..HealthCheck::DEFAULT
    };
    let options = ChannelOptions {
        health_check: Some(HealthCheckSetting::On(every_minute)),
        ..ChannelOptions::default()
    };
    let checks = [options, ChannelOptions::without_health_checks()].map(|options| {
        ChannelSettings::new(
            &options,
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "port",
            DEFAULT_STREAM_WINDOW,
        )
        .health_check
    });

    assert_eq!(checks, [Some(every_minute), None]);
}

#[test]
fn should_take_the_window_of_the_options_then_the_flavour_then_the_driver() {
    let options = ChannelOptions {
        stream_window: Some(8),
        ..ChannelOptions::default()
    };
    let windows = [
        ChannelSettings::new(
            &options,
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "worker",
            1024,
        )
        .window,
        ChannelSettings::new(
            &ChannelOptions::default(),
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "worker",
            1024,
        )
        .window,
        ChannelSettings::new(
            &ChannelOptions::default(),
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "port",
            1024,
        )
        .window,
    ];

    assert_eq!(windows, [8, 64, 1024]);
}

#[test]
fn should_take_the_timeout_of_the_flavour() {
    let timeouts = ["worker", "port"].map(|transport| {
        ChannelSettings::new(
            &ChannelOptions::default(),
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            transport,
            1024,
        )
        .timeout
    });

    assert_eq!(timeouts, [Some(Duration::from_secs(2)), None]);
}

#[test]
fn should_take_the_most_a_message_takes_of_the_options_then_the_flavour_then_the_default() {
    let options = ChannelOptions {
        max_message: Some(16),
        ..ChannelOptions::default()
    };
    let message_limits = [
        ChannelSettings::new(
            &options,
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "worker",
            1024,
        )
        .max_message,
        ChannelSettings::new(
            &ChannelOptions::default(),
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "worker",
            1024,
        )
        .max_message,
        ChannelSettings::new(
            &ChannelOptions::default(),
            OptionFixtures::VALIDATION,
            OptionFixtures::FLAVOURS,
            "port",
            1024,
        )
        .max_message,
    ];

    assert_eq!(message_limits, [16, 1024, DEFAULT_MAX_MESSAGE as usize]);
}
