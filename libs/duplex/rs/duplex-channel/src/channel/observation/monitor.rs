use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use duplex_core::{ErrorCode, Role, Version};
use duplex_transport::endpoint::Teardown;
use duplex_transport::{EventKind, GaugeSource, HandshakeState, RouteEvents};

use super::{ChannelFact, ChannelObserver, ChannelObserverFactory, ChannelOccupancy};
use crate::Health;

pub(in crate::channel) struct ChannelMonitor {
    pub(in crate::channel) observer: Option<Rc<dyn ChannelObserver>>,
    events: Option<Box<dyn RouteEvents>>,
    phase: Cell<HandshakeState>,
}

impl ChannelMonitor {
    pub(in crate::channel) fn new(
        factory: Option<Arc<dyn ChannelObserverFactory>>,
        events: Option<Box<dyn RouteEvents>>,
        channel: u32,
        role: Role,
    ) -> Option<Self> {
        if factory.is_none() && events.is_none() {
            return None;
        }

        Some(Self {
            observer: factory.map(|factory| factory.create(channel, role)),
            events,
            phase: Cell::new(if role == Role::Provider {
                HandshakeState::Idle
            } else {
                HandshakeState::InFlight
            }),
        })
    }

    pub(in crate::channel) fn set_phase(&self, phase: HandshakeState) {
        self.phase.set(phase);
    }

    pub(in crate::channel) fn wait_for_output(&self) {
        if self.phase.get() == HandshakeState::Validating {
            self.phase.set(HandshakeState::Processing);
        }
    }

    pub(in crate::channel) fn phase(&self) -> HandshakeState {
        self.phase.get()
    }

    fn record_event(&self, kind: impl FnOnce() -> EventKind) {
        if let Some(events) = &self.events {
            let kind = kind();

            duplex_transport::ObservationScope::publish(|| events.record(self.phase(), kind));
        }
    }

    pub(in crate::channel) fn activate(&self, core: Version, protocol: Version) {
        self.phase.set(HandshakeState::Success);
        if let Some(observer) = &self.observer {
            observer.publish(ChannelFact::Activated);
        }

        self.record_event(|| EventKind::SessionActivation { core, protocol });
    }

    pub(in crate::channel) fn refuse(&self, reason: ErrorCode) {
        self.record_event(|| EventKind::HandshakeRefusal(reason));
        self.phase.set(HandshakeState::Idle);
    }

    pub(in crate::channel) fn publish_health(&self, health: Health) {
        if let Some(observer) = &self.observer {
            observer.publish(ChannelFact::HealthPublished(health));
        }

        self.record_event(|| match health {
            Health::Healthy => EventKind::HealthRecovery,
            Health::Unhealthy => EventKind::HealthDegradation,
        });
    }

    pub(in crate::channel) fn retire(
        &self,
        source: &impl GaugeSource<ChannelOccupancy>,
        reason: ErrorCode,
        final_close: bool,
        has_handshake_failure: impl FnOnce() -> bool,
        teardown: &mut Teardown,
    ) -> Option<Finalization<'_>> {
        let guard = if final_close && let Some(observer) = &self.observer {
            teardown.run(|| {
                duplex_transport::ObservationScope::publish(|| {
                    observer.begin_end(reason, source.gauges(true));
                });
            });

            Some(Finalization(observer.as_ref()))
        } else {
            None
        };

        if self.phase() == HandshakeState::Success {
            if let Some(observer) = &self.observer {
                teardown.run(|| observer.publish(ChannelFact::Retired));
            }

            teardown.run(|| self.record_event(|| EventKind::SessionEnd(reason)));
        }

        if final_close {
            teardown.run(|| {
                self.record_event(|| {
                    if has_handshake_failure() {
                        EventKind::HandshakeFailure(reason)
                    } else {
                        EventKind::ChannelClosure(reason)
                    }
                });
            });
        } else {
            self.phase.set(HandshakeState::Idle);
        }

        guard
    }
}

pub(in crate::channel) struct Finalization<'a>(&'a dyn ChannelObserver);

impl Drop for Finalization<'_> {
    fn drop(&mut self) {
        let mut teardown = Teardown::default();

        teardown.run(|| duplex_transport::ObservationScope::publish(|| self.0.finish()));
        teardown.finish();
    }
}
