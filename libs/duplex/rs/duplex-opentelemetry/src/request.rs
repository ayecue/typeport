use duplex_core::ErrorCode;
use duplex_event_log::{EventKind, LogEvent, LogLevel};
use opentelemetry::trace::{SpanKind, Status, TraceContextExt, Tracer};
use opentelemetry::{Context, KeyValue};

use crate::Attribute;

/// Either channel role can initiate a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestDirection {
    Outgoing,
    Incoming,
}

#[must_use]
pub struct RequestSpan {
    context: Context,
}

impl RequestSpan {
    /// `None` inherits the current context. Use `Some(&Context::new())` for a root span.
    pub fn start<T: Tracer>(
        tracer: &T,
        direction: RequestDirection,
        method: &'static str,
        parent: Option<&Context>,
    ) -> Self
    where
        T::Span: Send + Sync + 'static,
    {
        let parent = parent.cloned().unwrap_or_else(Context::current);
        let kind = match direction {
            RequestDirection::Outgoing => SpanKind::Client,
            RequestDirection::Incoming => SpanKind::Server,
        };
        let span = tracer
            .span_builder("typeport.duplex.request")
            .with_kind(kind)
            .with_attributes([KeyValue::new("rpc.method", method)])
            .start_with_context(tracer, &parent);

        Self {
            context: parent.with_span(span),
        }
    }

    pub fn context(&self) -> &Context {
        &self.context
    }

    /// The caller selects relevant events: a transport log can cover concurrent requests.
    pub fn record_event(&self, event: LogEvent) {
        let name = match event.kind {
            EventKind::SessionActivation { .. } => "typeport.duplex.session_activated",
            EventKind::SessionEnd(_) => "typeport.duplex.session_ended",
            EventKind::ChannelClosure(_) if event.level() == LogLevel::Warning => {
                "typeport.duplex.channel_closed_for_overload"
            }
            EventKind::ChannelClosure(_) => "typeport.duplex.channel_closed",
            EventKind::HandshakeFailure(_) => "typeport.duplex.handshake_failure",
            EventKind::HandshakeRefusal(_) => "typeport.duplex.handshake_refused",
            EventKind::HealthDegradation => "typeport.duplex.health_unhealthy",
            EventKind::HealthRecovery => "typeport.duplex.health_recovered",
            EventKind::TransportEnd(_) if event.level() == LogLevel::Warning => {
                "typeport.duplex.transport_error"
            }
            EventKind::TransportEnd(_) => "typeport.duplex.transport_ended",
        };

        self.context.span().add_event(name, Attribute::event(event));
    }

    pub fn finish<T, E>(self, result: &Result<T, E>) {
        if result.is_ok() {
            self.context.span().set_status(Status::Ok);
        } else {
            self.record_failure("_OTHER");
        }
    }

    pub fn fail(self, reason: ErrorCode) {
        self.record_failure(Attribute::reason(reason));
    }

    fn record_failure(&self, error_type: &'static str) {
        let span = self.context.span();

        span.set_attribute(KeyValue::new("error.type", error_type));
        span.set_status(Status::error("request failed"));
    }
}

impl Drop for RequestSpan {
    fn drop(&mut self) {
        // Context clones can outlive the request, including after future cancellation.
        self.context.span().end();
    }
}
