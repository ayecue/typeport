use std::cell::RefCell;

use duplex_channel::ChannelOptions;
use duplex_client::ClientChannel;
use duplex_core::Capabilities;
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::{ManualScheduler, Memory, MemoryQueue};
use duplex_transport::{
    CompletionMode, Driver, EntropyUnavailable, Security, SecurityRole, Submission, Transport,
};
use typecast_stream::OutboundRecord;

#[derive(Default)]
pub struct HandshakeDriver {
    scheduler: ManualScheduler,
    batch: RefCell<Option<Vec<u8>>>,
}

impl HandshakeDriver {
    pub fn batch(&self) -> Vec<u8> {
        self.batch
            .borrow()
            .clone()
            .expect("missing handshake message")
    }

    pub fn acknowledge(transport: &Transport<Self>) {
        transport.driver().batch.take().unwrap();
        transport.downgrade().resume_writes();
    }
}

impl Driver for HandshakeDriver {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Untracked;

    fn start(
        &self,
        _: duplex_transport::WeakTransport<Self>,
    ) -> Result<(), duplex_transport::StartError> {
        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "handshake"
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn is_writable(&self) -> bool {
        self.batch.borrow().is_none()
    }

    fn submit(&self, batch: OutboundRecord, _: u64) -> Submission {
        assert!(self.is_writable(), "previous batch still in flight");
        self.batch.replace(Some(batch.into_vec()));

        Submission::Untracked
    }
}

pub const CLIENT_IDENTITY: [u8; 32] = [1; 32];
pub const PROVIDER_IDENTITY: [u8; 32] = [2; 32];
pub const SECURE_FIXTURES: [&str; 5] = [
    "secureFirst",
    "secureSecond",
    "secureThird",
    "secureClientBatch",
    "secureProviderBatch",
];

pub struct SecurityFixture;

impl SecurityFixture {
    pub fn create_identified_security(
        role: SecurityRole,
        identity: [u8; 32],
        trusted_identity: [u8; 32],
    ) -> Security {
        Security::new(role)
            .with_identity(identity)
            .with_pinned_keys(vec![Security::derive_public_key(trusted_identity)])
    }

    #[allow(clippy::unnecessary_wraps)]
    pub fn fill_zeros(bytes: &mut [u8]) -> Result<(), EntropyUnavailable> {
        bytes.fill(0);

        Ok(())
    }

    pub fn create_authenticated_transports() -> (Transport<Memory>, Transport<Memory>, MemoryQueue)
    {
        Memory::create_secure_transports(
            Self::create_identified_security(
                SecurityRole::Initiator,
                CLIENT_IDENTITY,
                PROVIDER_IDENTITY,
            ),
            Self::create_identified_security(
                SecurityRole::Responder,
                PROVIDER_IDENTITY,
                CLIENT_IDENTITY,
            ),
        )
    }

    pub fn create_calculator(
        (near, far, queue): (Transport<Memory>, Transport<Memory>, MemoryQueue),
    ) -> (
        ClientChannel<User, Memory>,
        ProviderChannel<Calculator, Memory>,
        MemoryQueue,
    ) {
        let user = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
            .connect()
            .unwrap();
        let mut calculator =
            duplex_provider::Provider::<Calculator, _>::new(&far, ChannelOptions::default());

        Adder.attach(&mut calculator);

        let calculator = calculator.listen().unwrap();

        (user, calculator, queue)
    }
}
