use std::time::Duration;

use duplex_core::{ChannelOptions, Health, HealthCheck, HealthCheckSetting};
use tokio::sync::mpsc;
use tokio::task;

use super::worker::ParentChannelOf;

/// A channel's health checks, run by the test through `Channel::check` instead of on their interval, so that no
/// check depends on how fast the worker starts or answers.
pub struct DrivenHealthChecks {
    channel: ParentChannelOf,
    changes: mpsc::UnboundedReceiver<Health>,
}

impl DrivenHealthChecks {
    pub const CLOSE_THRESHOLD: usize = 3;

    /// The interval outlasts every test. A single missed check makes the connection unhealthy.
    pub fn options() -> ChannelOptions {
        ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                interval: Duration::from_secs(3600),
                unhealthy_threshold: 0,
                close_threshold: Self::CLOSE_THRESHOLD,
            })),
            ..ChannelOptions::default()
        }
    }

    pub fn attach(channel: &ParentChannelOf) -> Self {
        let (changes, change_receiver) = mpsc::unbounded_channel();

        channel.subscribe_health(move |health| {
            let _ = changes.send(health);
        });

        Self {
            channel: channel.clone(),
            changes: change_receiver,
        }
    }

    /// Checks until the worker has answered more pings than the close threshold allows missing. Each unanswered check
    /// sends a ping and makes the connection unhealthy, and only the answer makes it healthy again.
    pub async fn answer_pings_beyond_close_threshold(&mut self) {
        let mut answered_pings = 0;

        while answered_pings <= Self::CLOSE_THRESHOLD {
            self.channel.check();
            if self.channel.health() == Health::Unhealthy {
                tokio::select! {
                    () = Self::recover(&mut self.changes) => answered_pings += 1,
                    reason = self.channel.close_event() => panic!("the connection closed: {reason:?}"),
                }
            }
        }
    }

    /// Checks until the connection closes. Activity that arrived before the worker went silent ends after finitely
    /// many checks, and then each check counts as missed.
    pub async fn miss_until_closed(&self) {
        while self.channel.close_reason().is_none() {
            self.channel.check();
            task::yield_now().await;
        }
    }

    async fn recover(changes: &mut mpsc::UnboundedReceiver<Health>) {
        while let Some(health) = changes.recv().await {
            if health == Health::Healthy {
                return;
            }
        }

        panic!("the channel dropped its health hook");
    }
}
