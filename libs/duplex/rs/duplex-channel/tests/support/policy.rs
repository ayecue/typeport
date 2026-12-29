use std::rc::Rc;

use duplex_channel::endpoint::{
    EndpointPolicy, Input, OpenControl, Registration, SessionCodec, SessionProposal, Transition,
};
use duplex_channel::{Channel, ChannelOptions};
use duplex_core::{ErrorCode, MessageSegment, Protocol};
use duplex_strategy::BatchPolicy;
use duplex_test_support::ManualScheduler;
use duplex_test_support::fixtures::calculator_client::{Calculation, User};
use duplex_transport::{Error, Transport};

use super::handshake::PolicyFixture;
use super::lifecycle::LifecycleDriver;

pub struct BatchFixture {
    pub user: Channel<User, LifecycleDriver>,
    pub transport: Transport<LifecycleDriver>,
    pub clock: ManualScheduler,
}

impl BatchFixture {
    pub fn create(policy: BatchPolicy) -> Self {
        Self::attach(policy, None)
    }

    pub fn attach(policy: BatchPolicy, codec: Option<Rc<dyn SessionCodec>>) -> Self {
        let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
        let user = Registration::new(&transport, ChannelOptions::without_health_checks())
            .with_batch_policy(policy)
            .attach(BatchEndpoint(codec), PolicyFixture::VALIDATION)
            .unwrap();

        LifecycleDriver::drain_tasks(&clock);

        Self {
            user,
            transport,
            clock,
        }
    }

    pub fn accept(&self, minor: u16) {
        self.transport.driver().acknowledge_calculator(minor);
        assert!(self.user.connection().is_some());
    }
}

struct BatchEndpoint(Option<Rc<dyn SessionCodec>>);

impl EndpointPolicy<User> for BatchEndpoint {
    fn initial_id(&self) -> u32 {
        1
    }

    fn start(&self, transition: &Transition<'_, User>) {
        transition.open(&OpenControl {
            protocol: Calculation::VERSION,
            fingerprint: 0,
            payload: &[],
        });
    }

    fn receive(&self, transition: &Transition<'_, User>, _: Input<'_>) {
        transition.install(SessionProposal {
            codec: self.0.clone(),
            ..SessionProposal::default()
        });
    }
}

pub struct BatchCodec;

impl SessionCodec for BatchCodec {
    fn encode_message(&self, id: u32, _: &[u8], minor: u16) -> Result<(u32, Vec<u8>), Error> {
        Ok((id + 1, minor.to_le_bytes().to_vec()))
    }

    fn encode_segment(
        &self,
        _: MessageSegment,
        _: u32,
        _: &[u8],
        _: u16,
    ) -> Result<Vec<u8>, Error> {
        unreachable!()
    }

    fn decode_message(&self, _: u32, _: &[u8], _: u16) -> Result<(u32, Vec<u8>), ErrorCode> {
        unreachable!()
    }

    fn decode_segment(
        &self,
        _: MessageSegment,
        _: u32,
        _: &[u8],
        _: u16,
    ) -> Result<Vec<u8>, Error> {
        unreachable!()
    }
}
