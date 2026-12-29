use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_worker::{ClientWorker, MemoryPair};
use duplex_opentelemetry::{RequestDirection, RequestSpan, SCOPE};
use duplex_provider::Provider;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::TokioScheduler;
use duplex_transport::TransportOptions;
use opentelemetry::KeyValue;
use opentelemetry::trace::{SpanKind, Status, TracerProvider};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use sample_client::calculator_client::{Add, User, UserChannel};
use sample_provider::calculator_v1_provider::{self, Calculator};
use tokio::runtime::Builder;
use tokio::task::LocalSet;
use tokio::time::timeout;

fn main() {
    let runtime = Builder::new_current_thread().enable_time().build().unwrap();

    LocalSet::new().block_on(&runtime, async {
        let (client, server) = MemoryPair::new(TokioScheduler::new(), ClientWorker, ProviderWorker)
            .prepare(TransportOptions::new(), TransportOptions::new());
        let options = ChannelOptions::without_health_checks();
        let provider = Provider::<Calculator, _>::new(server.transport(), options.clone());

        provider.handle(|message: calculator_v1_provider::Add, reply, _| {
            reply.respond(message.a + message.b);
        });

        let _listener = provider.listen().unwrap();
        let user = Client::<User, _>::new(client.transport(), options)
            .connect()
            .unwrap();
        let _transports = (client.start().unwrap(), server.start().unwrap());
        let exporter = InMemorySpanExporter::default();
        let traces = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .build();
        let tracer = traces.tracer(SCOPE);
        let span = RequestSpan::start(&tracer, RequestDirection::Outgoing, "Add", None);
        let request = user.send_add(&Add { a: 20, b: 22 }).unwrap();
        let result = timeout(Duration::from_secs(5), request).await.unwrap();

        span.finish(&result);
        assert_eq!(result, Ok(42));

        let spans = exporter.get_finished_spans().unwrap();

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].name, "typeport.duplex.request");
        assert_eq!(spans[0].span_kind, SpanKind::Client);
        assert_eq!(spans[0].attributes, [KeyValue::new("rpc.method", "Add")]);
        assert_eq!(spans[0].status, Status::Ok);
    });
}
