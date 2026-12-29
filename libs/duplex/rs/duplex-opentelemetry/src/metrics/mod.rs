mod gauge;
mod instruments;

use duplex_metrics_channel::{ChannelMetrics, ChannelMetricsReader, SampleState as ChannelState};
use duplex_metrics_transport::{MetricsReader, SampleState as TransportState, TransportMetrics};
use instruments::InstrumentSet;
use opentelemetry::metrics::Meter;

struct Source<R, S> {
    reader: R,
    previous: Option<S>,
}

/// Use one sampler per meter on the Duplex owner thread. Register each source once.
pub struct Metrics {
    transports: Vec<Source<MetricsReader, TransportMetrics>>,
    channels: Vec<Source<ChannelMetricsReader, ChannelMetrics>>,
    transport: InstrumentSet<TransportMetrics>,
    channel: InstrumentSet<ChannelMetrics>,
}

impl Metrics {
    pub fn new(meter: &Meter) -> Self {
        Self {
            transports: Vec::new(),
            channels: Vec::new(),
            transport: InstrumentSet::create_transport(meter),
            channel: InstrumentSet::create_channel(meter),
        }
    }

    pub fn add_transport(&mut self, reader: MetricsReader) {
        self.transports.push(Source {
            reader,
            previous: None,
        });
    }

    pub fn add_channel(&mut self, reader: ChannelMetricsReader) {
        self.channels.push(Source {
            reader,
            previous: None,
        });
    }

    /// Includes the detailed credit scan. Ended and detached readers retire after their final sample.
    pub fn record(&mut self) {
        self.transports.retain_mut(|source| {
            let sample = source.reader.read();

            self.transport.record(
                &sample,
                source.previous.as_ref(),
                None,
                sample.state == TransportState::Live,
            );
            source.previous = Some(sample);

            matches!(
                sample.state,
                TransportState::Live | TransportState::EndTransition
            )
        });
        self.channels.retain_mut(|source| {
            let sample = source.reader.read_detailed();

            self.channel.record(
                &sample,
                source.previous.as_ref(),
                Some(sample.role),
                sample.state == ChannelState::Live,
            );
            source.previous = Some(sample);

            matches!(
                sample.state,
                ChannelState::Live | ChannelState::EndTransition
            )
        });
        self.transport.publish();
        self.channel.publish();
    }
}
