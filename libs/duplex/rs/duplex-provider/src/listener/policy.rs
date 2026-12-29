mod acceptance;

use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::endpoint::{
    Completion, Continuation, DeferredInput, EndpointPolicy, Input, Transition, VersionTable,
};
use duplex_core::{ErrorCode, Peer, Protocol, ProviderSide};

use super::claim::Claim;
use super::output::ListenerOutput;
use super::replay::ReplayStore;
use crate::ProviderProtocol;
use crate::handshake::{EncodedRefusal, HandshakeCodec, Negotiation, PendingConnection};
use crate::migration::MigrationTable;

pub(crate) type ConnectCallback<Pr> = Rc<dyn Fn(<Pr as Protocol>::Open, PendingConnection<Pr>)>;

/// Accepts one client at a time and listens again after each session.
pub(crate) struct Listener<Pr: Protocol> {
    migrations: MigrationTable,
    handler: Option<ConnectCallback<Pr>>,
    codec: HandshakeCodec<Pr>,
    claim: Claim<Pr>,
    output: ListenerOutput,
    replay: ReplayStore,
    deferred_input: RefCell<Option<DeferredInput>>,
}

impl<Pr: Protocol> Listener<Pr> {
    pub(crate) fn new(
        migrations: MigrationTable,
        handler: Option<ConnectCallback<Pr>>,
        codec: HandshakeCodec<Pr>,
    ) -> Self {
        Self {
            migrations,
            handler,
            codec,
            claim: Claim::default(),
            output: ListenerOutput::default(),
            replay: ReplayStore::default(),
            deferred_input: RefCell::new(None),
        }
    }

    fn refuse<P: Peer<Side = ProviderSide, Protocol = Pr>>(
        &self,
        transition: &Transition<'_, P>,
        open_id: u32,
        refusal: EncodedRefusal,
    ) {
        let majors = self.migrations.collect_majors(Pr::VERSION.major);

        self.output
            .refuse(transition, open_id, refusal.into_control::<Pr>(majors));
    }

    fn claim<P: Peer<Side = ProviderSide, Protocol = Pr>>(
        &self,
        transition: &Transition<'_, P>,
        open_id: u32,
    ) -> Option<Completion> {
        let completion = self.claim.begin(transition, open_id)?;

        self.output.cancel_listen(transition, &completion);

        completion.is_current().then_some(completion)
    }
}

impl<P: Peer<Side = ProviderSide>> EndpointPolicy<P> for Listener<P::Protocol>
where
    P::Protocol: ProviderProtocol,
{
    fn continuation(&self) -> Continuation {
        Continuation::Restart
    }

    fn start(&self, transition: &Transition<'_, P>) {
        self.output.listen(transition);
    }

    fn receive(&self, transition: &Transition<'_, P>, input: Input<'_>) {
        let Input::Open {
            id,
            core,
            protocol,
            fingerprint,
            payload,
        } = input
        else {
            return;
        };

        if self.claim.matches(transition, id) || self.output.is_refusing(transition, id) {
            return;
        }

        let native = VersionTable {
            version: P::Protocol::VERSION,
            versions: P::Protocol::VERSIONS,
        };
        let mut candidate =
            match Negotiation::resolve(&self.migrations, native, core, protocol, fingerprint) {
                Ok(candidate) => candidate,
                Err(reason) => return self.refuse(transition, id, EncodedRefusal::new(reason)),
            };

        if let Some(connection) = transition.connection() {
            if let Some(control) = self.replay.find(id, connection) {
                transition.replay(&control);
            } else {
                self.refuse(transition, id, EncodedRefusal::new(ErrorCode::Busy));
            }

            return;
        }

        let Some(completion) = self.claim(transition, id) else {
            return;
        };

        let older_minor = candidate.protocol().minor;
        let migrated_open;
        let open_payload =
            if let Some(session) = candidate.instantiate_session(P::Protocol::VERSION) {
                match session.migrate_open(payload, older_minor) {
                    Ok(bytes) => {
                        migrated_open = bytes;

                        migrated_open.as_slice()
                    }
                    Err(reason) => {
                        if completion.is_current() {
                            let settle = self.claim.create_settlement(completion, candidate);

                            settle(Err(Err(reason)));
                        }

                        return;
                    }
                }
            } else {
                payload
            };

        let open = (self.codec.decode_open)(open_payload);

        if !completion.is_current() {
            return;
        }

        let settle = self.claim.create_settlement(completion, candidate);
        let Ok(open) = open else {
            return settle(Err(Err(ErrorCode::MalformedMessage)));
        };

        if let Some(handler) = &self.handler {
            handler(open, PendingConnection::new(settle));
        } else if P::Protocol::HANDSHAKE {
            settle(Err(Err(ErrorCode::UnhandledMessage)));
        } else {
            settle(P::Protocol::AUTOMATIC_ACK.ok_or(Err(ErrorCode::MalformedMessage)));
        }
    }

    fn defer(&self, input: DeferredInput) {
        self.deferred_input.borrow_mut().get_or_insert(input);
    }

    fn take_deferred(&self) -> Option<DeferredInput> {
        self.deferred_input.take()
    }

    fn resume(&self, transition: &Transition<'_, P>) {
        let Some(work) = self.claim.take_work() else {
            return;
        };

        if let Some(work) = self.finish(transition, work)
            && transition.is_current()
        {
            self.claim.restore_work(work);
            transition.request_capacity();
        }
    }

    fn retire(&self) {
        self.replay.clear();
        self.claim.take_work();
    }

    fn detach(&self) {
        self.deferred_input.take();
    }
}
