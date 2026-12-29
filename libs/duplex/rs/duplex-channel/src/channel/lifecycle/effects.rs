use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_transport::endpoint::Teardown;
use duplex_transport::frame::Control;
use duplex_transport::{Driver, Error};

use super::ChannelEmitter;
use crate::channel::connection::{Effect, EffectContainer};
use crate::channel::context::ExchangeContext;
use crate::channel::dispatch::DeadlineTimer;
use crate::channel::input::SessionInput;
use crate::channel::output::PendingSender;
use crate::endpoint::{DeferredInput, EndpointPolicy};

pub(in crate::channel) struct ConnectionEffectHandler<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
    input: &'a SessionInput,
    events: &'a ChannelEmitter,
    deadlines: &'a DeadlineTimer<D>,
    policy: &'a dyn EndpointPolicy<P>,
    on_restart: &'a dyn Fn(),
    on_deferred_input: &'a dyn Fn(DeferredInput),
}

impl<'a, P: Peer, D: Driver> ConnectionEffectHandler<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        input: &'a SessionInput,
        events: &'a ChannelEmitter,
        deadlines: &'a DeadlineTimer<D>,
        policy: &'a dyn EndpointPolicy<P>,
        on_restart: &'a dyn Fn(),
        on_deferred_input: &'a dyn Fn(DeferredInput),
    ) -> Self {
        Self {
            exchange,
            input,
            events,
            deadlines,
            policy,
            on_restart,
            on_deferred_input,
        }
    }

    pub(in crate::channel) fn apply(&self, effects: EffectContainer, mut teardown: Teardown) {
        let mut effects = effects.into_iter();
        let mut later = Teardown::default();

        later.run(|| self.apply_each(&mut effects, &mut teardown));
        // A panic during teardown precedes any panic that escaped the remaining effects.
        teardown.absorb(later);
        // The last role detail can run user Drop code. Release it outside the unwinding of a callback.
        teardown.run(|| drop(effects));
        teardown.finish();
    }

    fn apply_each(&self, effects: &mut impl Iterator<Item = Effect>, end_teardown: &mut Teardown) {
        let mut retirement = None;

        for effect in effects {
            match effect {
                Effect::Post {
                    control,
                    connection,
                    attempt,
                    generation,
                } => {
                    if attempt.is_some_and(|attempt| !self.exchange.lifecycle.is_attempt(attempt))
                        || generation.is_some_and(|generation| {
                            !self.exchange.lifecycle.is_generation(generation)
                        })
                    {
                        continue;
                    }

                    self.exchange.post_control(control, connection, attempt);
                }
                Effect::Connection {
                    connection,
                    generation,
                    session,
                } => {
                    if !self.exchange.is_live(generation) {
                        continue;
                    }

                    self.exchange
                        .output
                        .cancel_handshake_retry(self.exchange.transport);
                    PendingSender::new(self.exchange).flush_queue(connection, generation, &session);
                }
                Effect::Release(active) => drop(active),
                Effect::Restart { attempt } => {
                    retirement.take();
                    if !self.input.controls.is_retiring()
                        && self.exchange.lifecycle.is_attempt(attempt)
                        && self.exchange.lifecycle.close_reason().is_none()
                        && !self.input.controls.is_closing()
                        && let Some(input) = self.policy.take_deferred()
                    {
                        (self.on_deferred_input)(input);
                    }

                    if self.exchange.lifecycle.is_attempt(attempt) {
                        (self.on_restart)();
                    }
                }
                Effect::End {
                    connection,
                    reason,
                    notify_remote,
                    final_close,
                } => {
                    if retirement.is_none() {
                        retirement = Some(self.input.controls.enter_retirement());
                    }

                    self.handle_end(connection, reason, notify_remote, final_close, end_teardown);
                }
                Effect::Close(reason) => self.handle_close(reason, end_teardown),
                Effect::Health { health, generation } => {
                    if generation
                        .is_none_or(|generation| self.exchange.lifecycle.is_generation(generation))
                    {
                        if let Some(monitor) = &self.exchange.lifecycle.monitor {
                            monitor.publish_health(health);
                        }

                        self.events.notify_health(health);
                    }
                }
                Effect::Enter {
                    state,
                    generation,
                    attempt,
                } => {
                    if generation.is_some_and(|generation| {
                        !self.exchange.lifecycle.is_generation(generation)
                    }) || attempt
                        .is_some_and(|attempt| !self.exchange.lifecycle.is_attempt(attempt))
                    {
                        continue;
                    }

                    if retirement.is_some() {
                        end_teardown.run(|| self.events.enter(&state));
                    } else {
                        self.events.enter(&state);
                    }
                }
            }
        }
    }

    fn handle_end(
        &self,
        connection: Option<ConnectionId>,
        reason: ErrorCode,
        notify_remote: bool,
        final_close: bool,
        teardown: &mut Teardown,
    ) {
        self.exchange.lifecycle.record_end_reason(reason);
        self.input.controls.clear_remote_close();
        self.exchange.output.controls().clear_open();
        self.exchange.output.controls().clear_handshake();
        if let Some(mark) = self.input.fragments.clear_all()
            && let Some(transport) = self.exchange.transport.upgrade()
        {
            teardown.run(|| transport.release_fragment_mark(mark));
        }

        teardown.run(|| self.deadlines.clear());
        self.exchange.output.capacity().clear_capacity_request();
        self.exchange.output.exchange_frames().clear();

        let responses = self
            .exchange
            .output
            .capacity()
            .take_all_deferred_responses();

        teardown.run(|| {
            self.exchange
                .store
                .handles()
                .release_all(&Error::ChannelEnd(reason));
        });
        teardown.run(|| self.policy.retire());
        for response in responses.into_values() {
            teardown.run(|| drop(response));
        }

        self.exchange
            .output
            .wake_writers(self.exchange.transport, teardown);
        if notify_remote && let Some(connection) = connection {
            teardown.run(|| self.post_close(connection, reason, final_close));
        }

        if let (Some(connection), Some(transport)) = (connection, self.exchange.transport.upgrade())
        {
            teardown.run(|| transport.release(connection));
        }

        if let Some(transport) = self.exchange.transport.upgrade() {
            teardown.run(|| transport.resume_dispatch());
            teardown.run(|| transport.refresh_capacity());
        }
    }

    fn post_close(&self, connection: ConnectionId, reason: ErrorCode, final_close: bool) {
        if final_close
            || self.exchange.lifecycle.close_reason().is_none()
            || self
                .exchange
                .transport
                .upgrade()
                .is_some_and(|transport| transport.has_capacity())
        {
            self.exchange
                .post_control(Control::Close { reason }, Some(connection), None);
        }
    }

    fn handle_close(&self, reason: ErrorCode, teardown: &mut Teardown) {
        teardown.run(|| self.exchange.lifecycle.stop_health_checks());
        self.input.controls.clear_remote_close();
        teardown.run(|| self.policy.detach());
        self.exchange.output.controls().clear_open();
        self.exchange.output.controls().clear_handshake();
        teardown.run(|| self.deadlines.clear());
        teardown.run(|| {
            self.exchange
                .output
                .detach_after_close(self.exchange.transport);
        });
        self.events.notify_close(reason, teardown);
    }
}
