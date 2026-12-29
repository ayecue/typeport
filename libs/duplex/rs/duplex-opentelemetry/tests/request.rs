use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_core::{ErrorCode, Role};
use duplex_event_log::{EventKind, EventLogExt};
use duplex_opentelemetry::{RequestDirection, RequestSpan, SCOPE};
use duplex_provider::Provider;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::future::Executor;
use duplex_transport::{FailureCategory, HandshakeState};
use opentelemetry::trace::{SpanId, SpanKind, Status, TraceContextExt, Tracer, TracerProvider};
use opentelemetry::{Context, KeyValue};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};

use crate::support::Peers;

#[test]
fn should_use_an_explicit_parent_and_exclude_application_data() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let tracer = provider.tracer(SCOPE);
    let application = Context::current_with_span(tracer.start("application"));
    let _guard = application.clone().attach();
    let client = RequestSpan::start(&tracer, RequestDirection::Outgoing, "Calculator.Add", None);
    let server = RequestSpan::start(
        &tracer,
        RequestDirection::Incoming,
        "Calculator.Add",
        Some(client.context()),
    );

    assert_eq!(
        Context::current().span().span_context(),
        application.span().span_context()
    );
    server.finish(&Err::<(), _>("private failure detail"));
    client.finish(&Ok::<_, ()>("private response"));

    let spans = exporter.get_finished_spans().unwrap();

    assert_eq!(spans.len(), 2);
    for span in &spans {
        assert_eq!(span.instrumentation_scope.name(), "typeport.duplex");
        assert_eq!(span.name, "typeport.duplex.request");
        assert!(span.events.is_empty());
    }

    let server = &spans[0];
    let client = &spans[1];

    assert_eq!(client.span_kind, SpanKind::Client);
    assert_eq!(server.span_kind, SpanKind::Server);
    assert_eq!(
        client.parent_span_id,
        application.span().span_context().span_id()
    );
    assert_eq!(
        client.attributes,
        [KeyValue::new("rpc.method", "Calculator.Add")]
    );
    assert_eq!(
        server.attributes,
        [
            KeyValue::new("rpc.method", "Calculator.Add"),
            KeyValue::new("error.type", "_OTHER"),
        ]
    );
    assert_eq!(server.parent_span_id, client.span_context.span_id());
    assert_eq!(
        server.span_context.trace_id(),
        client.span_context.trace_id()
    );
    assert_eq!(client.status, Status::Ok);
    assert_eq!(server.status, Status::error("request failed"));
}

#[test]
fn should_end_a_root_span_on_cancellation_even_with_a_context_clone() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let tracer = provider.tracer(SCOPE);
    let _guard = Context::current_with_span(tracer.start("application")).attach();
    let request = RequestSpan::start(
        &tracer,
        RequestDirection::Incoming,
        "Calculator.Add",
        Some(&Context::new()),
    );
    let context = request.context().clone();
    let future = async move {
        std::future::pending::<()>().await;
        request.finish(&Ok::<(), ()>(()));
    };

    assert!(context.span().is_recording());
    drop(future);
    assert!(!context.span().is_recording());

    let spans = exporter.get_finished_spans().unwrap();

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].parent_span_id, SpanId::INVALID);
    assert_eq!(&spans[0].span_context, context.span().span_context());
    drop(context);
    assert_eq!(exporter.get_finished_spans().unwrap().len(), 1);
}

#[test]
fn should_attach_only_selected_log_records_without_channel_or_session_identifiers() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let tracer = provider.tracer(SCOPE);
    let peers = Peers::new();
    let mut log = peers.client.take_log_reader().unwrap();
    let request = RequestSpan::start(&tracer, RequestDirection::Outgoing, "Calculator.Add", None);
    let user = Client::<User, _>::new(&peers.client, ChannelOptions::without_health_checks())
        .connect()
        .unwrap();
    let _service =
        Provider::<Calculator, _>::new(&peers.provider, ChannelOptions::without_health_checks())
            .listen()
            .unwrap();

    peers.deliver();

    let response = user.send(&Add { a: 2, b: 3 }).unwrap();

    peers
        .client
        .downgrade()
        .handle_failure(ErrorCode::ConnectionLoss, FailureCategory::Read);

    let events = log.read(8);

    assert_eq!(events.len(), 4);
    assert!(events[0].channel.is_some() && events[0].session.is_some());
    for event in events {
        request.record_event(event);
    }

    let result = Executor::poll_ready_output(response);

    assert!(result.is_err());
    request.fail(ErrorCode::ConnectionLoss);

    let spans = exporter.get_finished_spans().unwrap();
    let events = &spans[0].events;

    assert_eq!(spans[0].status, Status::error("request failed"));
    assert_eq!(
        spans[0].attributes,
        [
            KeyValue::new("rpc.method", "Calculator.Add"),
            KeyValue::new("error.type", "connection_loss"),
        ]
    );
    assert_eq!(events.len(), 4);
    for (event, name) in events.iter().zip([
        "typeport.duplex.session_activated",
        "typeport.duplex.session_ended",
        "typeport.duplex.channel_closed",
        "typeport.duplex.transport_error",
    ]) {
        assert_eq!(event.name, name);
    }

    let level = KeyValue::new("typeport.duplex.level", "information");
    let role = KeyValue::new("typeport.duplex.role", "client");
    let active = KeyValue::new("typeport.duplex.handshake_state", "success");
    let reason = KeyValue::new("typeport.duplex.reason", "connection_loss");

    assert_eq!(
        events[0].attributes,
        [level.clone(), role.clone(), active.clone()]
    );
    for event in &events[1..3] {
        assert_eq!(
            event.attributes,
            [level.clone(), role.clone(), reason.clone(), active.clone()]
        );
    }

    assert_eq!(
        events[3].attributes,
        [
            KeyValue::new("typeport.duplex.level", "warning"),
            reason,
            KeyValue::new("typeport.duplex.failure_category", "read"),
        ]
    );
}

#[test]
fn should_distinguish_overload_health_handshake_and_normal_transport_events() {
    let peers = Peers::new();
    let mut log = peers.provider.take_log_reader().unwrap();
    let route = peers.provider.bind_events(42, Role::Provider).unwrap();
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let tracer = provider.tracer(SCOPE);
    let request = RequestSpan::start(&tracer, RequestDirection::Outgoing, "Calculator.Add", None);
    let cases = [
        (
            EventKind::ChannelClosure(ErrorCode::Overload),
            "channel_closed_for_overload",
            "warning",
            Some("overload"),
        ),
        (
            EventKind::HealthDegradation,
            "health_unhealthy",
            "warning",
            None,
        ),
        (
            EventKind::HealthRecovery,
            "health_recovered",
            "information",
            None,
        ),
        (
            EventKind::HandshakeFailure(ErrorCode::Timeout),
            "handshake_failure",
            "warning",
            Some("timeout"),
        ),
        (
            EventKind::HandshakeRefusal(ErrorCode::Denial),
            "handshake_refused",
            "warning",
            Some("denial"),
        ),
    ];

    for (kind, ..) in cases {
        route.record(HandshakeState::Validating, kind);
    }

    peers
        .provider
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
    for event in log.read(8) {
        request.record_event(event);
    }

    request.finish(&Ok::<(), ()>(()));

    let spans = exporter.get_finished_spans().unwrap();

    assert_eq!(spans[0].span_kind, SpanKind::Client);
    assert_eq!(spans[0].events.len(), cases.len() + 1);
    for (event, (_, name, level, reason)) in spans[0].events.iter().zip(cases) {
        assert_eq!(event.name, format!("typeport.duplex.{name}"));

        let mut attributes = vec![
            KeyValue::new("typeport.duplex.level", level),
            KeyValue::new("typeport.duplex.role", "provider"),
        ];

        if let Some(reason) = reason {
            attributes.push(KeyValue::new("typeport.duplex.reason", reason));
        }

        attributes.push(KeyValue::new(
            "typeport.duplex.handshake_state",
            "validating",
        ));
        assert_eq!(event.attributes, attributes);
    }

    let end = spans[0].events.last().unwrap();

    assert_eq!(end.name, "typeport.duplex.transport_ended");
    assert_eq!(
        end.attributes,
        [
            KeyValue::new("typeport.duplex.level", "information"),
            KeyValue::new("typeport.duplex.reason", "closed_channel"),
        ]
    );
}
