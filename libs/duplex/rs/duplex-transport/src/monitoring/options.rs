use std::sync::Arc;

use super::{EventSinkFactory, TransportObserverFactory};

/// Shared configuration; factories create local state for each connection.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TransportOptions {
    pub(crate) observer: Option<Arc<dyn TransportObserverFactory>>,
    pub(crate) events: Option<Arc<dyn EventSinkFactory>>,
}

impl TransportOptions {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_observer(mut self, factory: impl TransportObserverFactory) -> Self {
        self.observer = Some(Arc::new(factory));

        self
    }

    #[must_use]
    pub fn with_event_sink(mut self, factory: impl EventSinkFactory) -> Self {
        self.events = Some(Arc::new(factory));

        self
    }
}
