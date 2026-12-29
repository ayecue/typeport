#![forbid(unsafe_code)]

mod registration;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use duplex_event_log::LogReader;
use duplex_metrics_channel::{ChannelMetricsReader, SampleState};
use duplex_metrics_transport::MetricsReader;
use registration::Registration;

use super::batch::{Batch, ChannelReport};
use super::worker::{Owner, Status};

#[derive(Default)]
pub struct FinishReport {
    pub skipped_ticks: u64,
    pub remaining_registrations: usize,
    pub unread_events: usize,
}

pub struct Sampler {
    owner: Owner,
    registry: ReaderRegistry,
    skipped_ticks: u64,
}

#[derive(Default)]
struct ReaderRegistry {
    sampler_id: u64,
    last_registration_id: u64,
    sequence: u64,
    transports: VecDeque<Registration>,
    channels: VecDeque<(u64, Instant, ChannelMetricsReader)>,
}

impl Sampler {
    pub(super) fn new(owner: Owner, sampler_id: u64) -> Self {
        Self {
            owner,
            registry: ReaderRegistry {
                sampler_id,
                ..ReaderRegistry::default()
            },
            skipped_ticks: 0,
        }
    }

    pub fn skipped_ticks(&self) -> u64 {
        self.skipped_ticks
    }

    fn allocate_registration_id(&mut self) -> Result<u64, Status> {
        self.owner.check()?;
        if self.registry.len() >= self.owner.reader_limit() {
            return Err(Status::Full);
        }

        let id = self
            .registry
            .last_registration_id
            .checked_add(1)
            .ok_or(Status::Full)?;

        self.registry.last_registration_id = id;

        Ok(id)
    }

    pub fn add_transport(
        &mut self,
        metrics: Option<MetricsReader>,
        events: Option<LogReader>,
    ) -> Result<u64, Status> {
        if metrics.is_none() && events.is_none() {
            return Err(Status::Disabled);
        }

        let id = self.allocate_registration_id()?;

        self.registry
            .transports
            .push_back(Registration::new(id, metrics, events));

        Ok(id)
    }

    pub fn add_channel(&mut self, metrics: Option<ChannelMetricsReader>) -> Result<u64, Status> {
        let metrics = metrics.ok_or(Status::Disabled)?;
        let id = self.allocate_registration_id()?;

        self.registry
            .channels
            .push_back((id, Instant::now(), metrics));

        Ok(id)
    }

    pub fn tick(&mut self, now: Instant) -> Status {
        if self.registry.len() == 0 {
            return self
                .owner
                .check()
                .map_or_else(|status| status, |()| Status::Idle);
        }

        let status = self.owner.submit(|| self.registry.capture(now));

        if status == Status::Skipped {
            self.skipped_ticks = self.skipped_ticks.saturating_add(1);
        }

        status
    }

    /// Call after local connections have closed, while the owner can still run.
    pub async fn finish(mut self, deadline: Instant) -> FinishReport {
        while self.registry.len() != 0 && Instant::now() < deadline {
            if self.tick(Instant::now()) == Status::Failure || self.registry.len() == 0 {
                break;
            }

            tokio::time::sleep(Duration::from_millis(1)).await;
        }

        FinishReport {
            skipped_ticks: self.skipped_ticks(),
            remaining_registrations: self.registry.len(),
            unread_events: self
                .registry
                .transports
                .iter()
                .map(Registration::unread)
                .sum(),
        }
    }
}

impl ReaderRegistry {
    fn len(&self) -> usize {
        self.transports.len() + self.channels.len()
    }

    fn capture(&mut self, time: Instant) -> Batch {
        self.sequence = self.sequence.saturating_add(1);

        let mut batch = Batch {
            sampler_id: self.sampler_id,
            sequence: self.sequence,
            time,
            transports: Vec::new(),
            channels: Vec::new(),
        };

        for _ in 0..self.transports.len().min(32) {
            let mut registration = self.transports.pop_front().unwrap();
            let (report, complete) = registration.capture(time);

            batch.transports.push(report);
            if !complete {
                self.transports.push_back(registration);
            }
        }

        for _ in 0..self.channels.len().min(32) {
            let (id, previous, reader) = self.channels.pop_front().unwrap();
            let sample = reader.read();

            batch.channels.push(ChannelReport {
                registration_id: id,
                sample_interval: time.saturating_duration_since(previous),
                metrics: sample,
            });
            if matches!(sample.state, SampleState::Live | SampleState::EndTransition) {
                self.channels.push_back((id, time, reader));
            }
        }

        batch
    }
}
