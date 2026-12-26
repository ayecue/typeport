use std::fmt::Debug;

use duplex_channel::ChannelOptions;
use duplex_core::Role;
use duplex_event_log::{EventLogExt, EventLogOptions, LogLevel, LogReader};
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions, ChannelMetricsReader};
use duplex_metrics_transport::{MetricsReader, TransportMetricsExt, TransportMetricsOptions};
use duplex_transport::{Driver, SecurityRole, Transport, TransportOptions};

use super::scenarios::runner::Recorder;
use super::security::{CLIENT_IDENTITY, PROVIDER_IDENTITY, SecurityFixture};

#[derive(Clone, Copy, Debug)]
pub struct Collectors {
    transport: bool,
    channel: bool,
    log: bool,
}

pub struct Readers {
    pub transport: Option<MetricsReader>,
    pub channel: Option<ChannelMetricsReader>,
    pub log: Option<LogReader>,
}

impl Collectors {
    pub fn check_parity<T: Debug + PartialEq>(run: impl Fn(Self) -> T) {
        let mut selections = (0..8).map(|bits| Self {
            transport: bits & 1 != 0,
            channel: bits & 2 != 0,
            log: bits & 4 != 0,
        });
        let baseline = run(selections.next().unwrap());

        for selection in selections {
            assert_eq!(baseline, run(selection), "{selection:?}");
        }
    }

    pub fn create_options(self, capacity: usize) -> (TransportOptions, ChannelOptions) {
        let mut transport = TransportOptions::new();
        let mut channel = ChannelOptions::without_health_checks();

        if self.transport {
            transport = transport.with_metrics();
        }

        if self.channel {
            channel = channel.with_metrics();
        }

        if self.log {
            transport = transport
                .with_logging(LogLevel::Information, capacity)
                .unwrap();
        }

        (transport, channel)
    }

    pub fn check_readers<D: Driver>(
        self,
        transport: &Transport<D>,
        channel: &impl ChannelMetricsExt,
    ) -> Readers {
        let readers = Readers {
            transport: transport.metrics(),
            channel: channel.metrics(),
            log: transport.take_log_reader(),
        };

        assert_eq!(readers.transport.is_some(), self.transport);
        assert_eq!(readers.channel.is_some(), self.channel);
        assert_eq!(readers.log.is_some(), self.log);
        assert!(transport.take_log_reader().is_none());

        readers
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Transcript {
    pub records: Vec<(Role, Vec<u8>)>,
}

impl Transcript {
    pub fn create_pair(options: TransportOptions, secure: bool) -> [Transport<Recorder>; 2] {
        let create = |role, identity, trusted, options| {
            if !secure {
                return Transport::prepare(Recorder::default(), options)
                    .start()
                    .unwrap();
            }

            let security = SecurityFixture::create_identified_security(role, identity, trusted)
                .with_batch_signatures()
                .with_entropy(SecurityFixture::fill_zeros);

            Transport::prepare_with_security(Recorder::default(), security, options)
                .start()
                .unwrap()
        };

        [
            create(
                SecurityRole::Initiator,
                CLIENT_IDENTITY,
                PROVIDER_IDENTITY,
                options.clone(),
            ),
            create(
                SecurityRole::Responder,
                PROVIDER_IDENTITY,
                CLIENT_IDENTITY,
                options,
            ),
        ]
    }

    pub fn deliver(&mut self, client: &Transport<Recorder>, provider: &Transport<Recorder>) {
        loop {
            let start = self.records.len();

            for (sender, source, destination) in [
                (Role::Client, client, provider),
                (Role::Provider, provider, client),
            ] {
                for batch in source.driver().take_sent_batches() {
                    destination.downgrade().receive(batch.clone());
                    self.records.push((sender, batch));
                }
            }

            if self.records.len() == start {
                break;
            }
        }
    }
}
