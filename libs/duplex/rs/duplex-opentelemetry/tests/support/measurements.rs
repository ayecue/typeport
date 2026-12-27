use std::collections::BTreeMap;

use duplex_opentelemetry::{Metrics, SCOPE};
use opentelemetry::KeyValue;
use opentelemetry::metrics::MeterProvider;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, SdkMeterProvider};

pub struct MeterFixture {
    provider: SdkMeterProvider,
    exporter: InMemoryMetricExporter,
}

impl MeterFixture {
    pub fn new() -> Self {
        let exporter = InMemoryMetricExporter::default();
        let provider = SdkMeterProvider::builder()
            .with_periodic_exporter(exporter.clone())
            .build();

        Self { provider, exporter }
    }

    pub fn create_metrics(&self) -> Metrics {
        Metrics::new(&self.provider.meter(SCOPE))
    }

    pub fn collect(&self) -> MetricSnapshot {
        self.provider.force_flush().unwrap();

        let exports = self.exporter.get_finished_metrics().unwrap();
        let mut result = MetricSnapshot::default();

        for scope in exports.last().unwrap().scope_metrics() {
            assert_eq!(scope.scope().name(), "typeport.duplex");

            for metric in scope.metrics() {
                let name = metric.name().strip_prefix("typeport.duplex.").unwrap();
                let unit = if name.contains("bytes") { "By" } else { "1" };

                assert_eq!(metric.unit(), unit, "{name}");

                match metric.data() {
                    AggregatedMetrics::U64(MetricData::Sum(sum)) => {
                        assert!(sum.is_monotonic());
                        for point in sum.data_points() {
                            let key = MetricSnapshot::key(name, point.attributes());

                            assert!(result.counts.insert(key, point.value()).is_none());
                        }
                    }
                    AggregatedMetrics::U64(MetricData::Gauge(gauge)) => {
                        for point in gauge.data_points() {
                            let key = MetricSnapshot::key(name, point.attributes());

                            assert!(result.gauges.insert(key, point.value()).is_none());
                        }
                    }
                    data => panic!("unexpected metric: {data:?}"),
                }
            }
        }

        result
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct MetricSnapshot {
    pub counts: BTreeMap<String, u64>,
    pub gauges: BTreeMap<String, u64>,
}

impl MetricSnapshot {
    fn key<'a>(name: &str, mut attributes: impl Iterator<Item = &'a KeyValue>) -> String {
        if name.starts_with("transport.") {
            assert!(attributes.next().is_none());

            return name.to_owned();
        }

        let attribute = attributes.next().unwrap();

        assert!(attributes.next().is_none());
        assert_eq!(attribute.key.as_str(), "typeport.duplex.role");
        assert!(matches!(
            attribute.value.as_str().as_ref(),
            "client" | "provider"
        ));

        format!("{name}:{}", attribute.value)
    }
}
