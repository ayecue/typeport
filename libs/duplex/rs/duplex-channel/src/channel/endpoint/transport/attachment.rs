use std::cell::Cell;
use std::rc::{Rc, Weak};

use duplex_core::definition::ErrorCode;
use duplex_core::{Peer, Protocol, Side};
use duplex_scheduler::Scheduler;
use duplex_transport::endpoint::{EndpointTransport, RegistrationError, Teardown};
use duplex_transport::{Driver, Transport};

use crate::channel::dispatch::DeadlineTimer;
use crate::channel::endpoint::ChannelEndpoint;
use crate::channel::endpoint::transition::TransitionCall;
use crate::channel::input::SessionInput;
use crate::channel::lifecycle::{ChannelEmitter, SessionLifecycle};
use crate::channel::observation::ChannelMonitor;
use crate::channel::options::{ChannelOptions, ChannelSettings};
use crate::channel::output::ChannelOutput;
use crate::channel::router::HandlerTable;
use crate::endpoint::{AttachError, EndpointPolicy, ValidationSettings};
use crate::exchange::ExchangeStore;

impl<P: Peer, D: Driver> ChannelEndpoint<P, D> {
    pub(in crate::channel) fn attach(
        transport: &Transport<D>,
        options: ChannelOptions,
        validation: ValidationSettings,
        policy: Box<dyn EndpointPolicy<P>>,
        events: ChannelEmitter,
        handlers: HandlerTable<P>,
    ) -> Result<(EndpointTransport<D>, Rc<Self>), AttachError> {
        let settings = ChannelSettings::new(
            &options,
            validation,
            <P::Protocol as Protocol>::FLAVOURS,
            transport.driver().transport_name(),
            D::STREAM_WINDOW,
        );
        let health_check = settings.health_check;
        let initial_id = policy.initial_id();
        let channel = P::Protocol::CHANNEL_ID;
        let continuation = policy.continuation();
        let monitor = ChannelMonitor::new(
            options.observer,
            transport.bind_events(channel, P::Side::ROLE),
            channel,
            P::Side::ROLE,
        );
        let lifecycle = SessionLifecycle::new(initial_id, continuation, health_check, monitor);
        let eligible = transport.matches_security(P::Protocol::SECURITY, P::Protocol::SIGNED);

        transport
            .attach_endpoint(channel, P::Side::ROLE, |transport| {
                Rc::new_cyclic(|this| Self {
                    this: Weak::clone(this),
                    transport,
                    settings,
                    policy,
                    eligible,
                    initial_id,
                    started: Cell::new(false),
                    lifecycle,
                    events,
                    store: ExchangeStore::default(),
                    handlers,
                    input: SessionInput::default(),
                    deadlines: DeadlineTimer::default(),
                    output: ChannelOutput::default(),
                })
            })
            .map_err(|error| match error {
                RegistrationError::Duplicate => AttachError::Duplicate {
                    channel,
                    role: P::Side::ROLE,
                },
                RegistrationError::TransportEnd(reason) => AttachError::TransportEnd(reason),
                RegistrationError::UnsupportedRole => unreachable!("checked by Attachment::attach"),
            })
    }

    pub(in crate::channel) fn schedule_start(&self, transport: &EndpointTransport<D>) {
        if !transport.is_active() {
            return;
        }

        let this = Weak::clone(&self.this);

        transport.scheduler().defer(Box::new(move || {
            if let Some(channel) = this.upgrade() {
                channel.start();
            }
        }));
    }

    pub(in crate::channel::endpoint) fn start(&self) {
        let Some(transport) = self
            .transport
            .upgrade()
            .filter(|_| self.close_reason().is_none())
        else {
            return;
        };

        if self.started.get() {
            return;
        }

        let mut teardown = Teardown::default();

        teardown.run(|| self.start_handshake(&transport));
        self.started.set(true);
        teardown.run(|| transport.wake_drains());
        teardown.finish();
    }

    fn start_handshake(&self, transport: &EndpointTransport<D>) {
        let end_reason = if self.eligible {
            transport.reason()
        } else {
            Some(ErrorCode::Insecure)
        };

        if let Some(reason) = end_reason {
            let effects = self.lifecycle.close(reason, false);

            self.apply(effects);

            return;
        }

        let this = Weak::clone(&self.this);

        self.lifecycle.start_health_checks(transport, move || {
            if let Some(channel) = this.upgrade() {
                channel.check();
            }
        });

        TransitionCall::start(self);
    }
}
