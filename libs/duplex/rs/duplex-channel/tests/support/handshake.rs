use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_channel::endpoint::{
    AckControl, Commit, EndpointPolicy, FailureDetail, Input, OpenControl, RefuseControl,
    SessionProposal, Transition, ValidationSettings,
};
use duplex_client::ClientChannel;
use duplex_core::{CORE, ConnectionId, ErrorCode, Protocol};
use duplex_test_support::fixtures::Directory;
use duplex_test_support::fixtures::calculator_client::{Calculation, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::fixtures::login_client::Member;
use duplex_test_support::fixtures::login_provider::Service;
use duplex_test_support::{Memory, MemoryQueue};

pub struct LoginFixture;

impl LoginFixture {
    pub fn create_pair() -> (
        ClientChannel<Member, Memory>,
        duplex_provider::Provider<Service, Memory>,
        MemoryQueue,
    ) {
        let (near, far, queue) = Memory::create_transports();

        (
            duplex_client::Client::new(&near, ChannelOptions::default())
                .open(&Directory::create_credentials())
                .unwrap(),
            duplex_provider::Provider::new(&far, ChannelOptions::default()),
            queue,
        )
    }
}

pub struct PolicyFixture;

impl PolicyFixture {
    pub const VALIDATION: ValidationSettings = ValidationSettings {
        input: true,
        output: true,
        output_limit: true,
    };

    fn create_refusal(reason: ErrorCode) -> RefuseControl {
        RefuseControl {
            reason,
            protocol: Calculation::VERSION,
            majors: vec![1],
            payload: Vec::new(),
        }
    }
}

/// Invokes operations outside their event and tries to resolve each event twice.
pub struct ProviderMisuse;

impl EndpointPolicy<Calculator> for ProviderMisuse {
    fn start(&self, transition: &Transition<'_, Calculator>) {
        assert!(transition.claim().is_none());
        transition.refuse(PolicyFixture::create_refusal(ErrorCode::Busy));
        transition.request_capacity();
        assert!(transition.random_bytes().is_none());
        transition.listen();
        transition.listen();
    }

    fn receive(&self, transition: &Transition<'_, Calculator>, _: Input<'_>) {
        transition.listen();

        let completion = transition.claim().unwrap();

        assert!(transition.claim().is_none());
        transition.refuse(PolicyFixture::create_refusal(ErrorCode::Busy));
        completion.resume();
    }

    fn resume(&self, transition: &Transition<'_, Calculator>) {
        transition.refuse(PolicyFixture::create_refusal(ErrorCode::UnhandledMessage));
        assert!(!transition.is_current());
        transition.request_capacity();
        transition.refuse(PolicyFixture::create_refusal(ErrorCode::Busy));
    }
}

/// Installs and fails without an `Ack`, then tries to resolve one twice.
pub struct ClientMisuse;

impl ClientMisuse {
    pub const OPEN_ID: u32 = 31;

    fn open(transition: &Transition<'_, User>) {
        transition.open(&OpenControl {
            protocol: Calculation::VERSION,
            fingerprint: 0,
            payload: &[],
        });
    }
}

impl EndpointPolicy<User> for ClientMisuse {
    fn initial_id(&self) -> u32 {
        Self::OPEN_ID
    }

    fn start(&self, transition: &Transition<'_, User>) {
        transition.install(SessionProposal::default());
        transition.fail(ErrorCode::Insecure, FailureDetail::default());
        Self::open(transition);
        Self::open(transition);
    }

    fn receive(&self, transition: &Transition<'_, User>, input: Input<'_>) {
        let can_install = transition.connection().is_none()
            && matches!(
                input,
                Input::Ack {
                    id: Self::OPEN_ID,
                    ..
                }
            );

        Self::open(transition);
        transition.install(SessionProposal::default());
        assert_eq!(transition.is_current(), !can_install);
        transition.fail(ErrorCode::Insecure, FailureDetail::default());
        transition.install(SessionProposal::default());
    }
}

/// Accepts every `Open` and records what each commit returned.
pub struct CommitRecorder(pub Rc<RefCell<Vec<Commit>>>);

impl EndpointPolicy<Calculator> for CommitRecorder {
    fn start(&self, transition: &Transition<'_, Calculator>) {
        transition.listen();
    }

    fn receive(&self, transition: &Transition<'_, Calculator>, _: Input<'_>) {
        transition.claim().unwrap().resume();
    }

    fn resume(&self, transition: &Transition<'_, Calculator>) {
        let control = AckControl {
            connection: ConnectionId::FIRST,
            core: CORE,
            protocol: Calculation::VERSION,
            fingerprint: 0,
            deprecation: None,
            payload: Vec::new(),
        };
        let outcome = transition.commit(&control, &SessionProposal::default());

        self.0.borrow_mut().push(outcome);
    }
}
