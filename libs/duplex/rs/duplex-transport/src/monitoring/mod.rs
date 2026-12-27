//! Integration contracts for owner-thread recorders. Updates must be bounded, infallible,
//! and local: never re-enter the runtime, run application code, or export from a recorder.
mod end;
mod event;
mod observer;
mod options;

pub use end::{FailureCategory, TransportEnd};
pub use event::{EventKind, EventSink, EventSinkFactory, HandshakeState, RouteEvents};
pub use observer::{
    Busy, GaugeSource, Observation, ObservationScope, TransportFact, TransportGauges,
    TransportObserver, TransportObserverFactory,
};
pub use options::TransportOptions;
