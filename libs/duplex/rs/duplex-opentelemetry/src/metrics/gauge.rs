use std::mem;
use std::sync::{Arc, Mutex};

use duplex_core::Role;
use opentelemetry::metrics::Meter;

use crate::Attribute;

#[derive(Clone, Copy, Default)]
struct Occupancy {
    transport: Option<u64>,
    client: Option<u64>,
    provider: Option<u64>,
}

pub(super) struct Gauge<S> {
    value: fn(&S) -> Option<usize>,
    sum: Occupancy,
    snapshot: Arc<Mutex<Occupancy>>,
}

impl<S> Gauge<S> {
    pub(super) fn new(
        meter: &Meter,
        name: String,
        unit: &'static str,
        value: fn(&S) -> Option<usize>,
    ) -> Self {
        let snapshot = Arc::new(Mutex::new(Occupancy::default()));
        let source = Arc::downgrade(&snapshot);

        // The SDK can collect on another thread. Only detached totals cross that boundary.
        meter
            .u64_observable_gauge(name)
            .with_unit(unit)
            .with_callback(move |observer| {
                let Some(source) = source.upgrade() else {
                    return;
                };
                let totals = *source.lock().unwrap();

                if let Some(value) = totals.transport {
                    observer.observe(value, &[]);
                }

                if let Some(value) = totals.client {
                    observer.observe(value, &[Attribute::role(Role::Client)]);
                }

                if let Some(value) = totals.provider {
                    observer.observe(value, &[Attribute::role(Role::Provider)]);
                }
            })
            .build();

        Self {
            value,
            sum: Occupancy::default(),
            snapshot,
        }
    }

    pub(super) fn accumulate(&mut self, sample: &S, role: Option<Role>) {
        if let Some(value) = (self.value)(sample) {
            let total = match role {
                None => &mut self.sum.transport,
                Some(Role::Client) => &mut self.sum.client,
                Some(Role::Provider) => &mut self.sum.provider,
            };

            *total = Some(total.unwrap_or_default().saturating_add(value as u64));
        }
    }

    pub(super) fn publish(&mut self) {
        *self.snapshot.lock().unwrap() = mem::take(&mut self.sum);
    }
}
