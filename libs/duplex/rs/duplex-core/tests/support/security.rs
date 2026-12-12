use duplex_core::{Channel, ChannelOptions, EntropyUnavailable, Security, SecurityRole, Transport};
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::{Memory, MemoryQueue};

pub const CLIENT_IDENTITY: [u8; 32] = [1; 32];

pub const PROVIDER_IDENTITY: [u8; 32] = [2; 32];

pub const SECURE_FIXTURES: [&str; 5] = [
    "secureFirst",
    "secureSecond",
    "secureThird",
    "secureClientBatch",
    "secureProviderBatch",
];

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

pub fn create_authenticated_transports() -> (Transport<Memory>, Transport<Memory>, MemoryQueue) {
    Memory::create_secure_transports(
        create_identified_security(SecurityRole::Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY),
        create_identified_security(SecurityRole::Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY),
    )
}

pub fn create_calculator(
    (near, far, queue): (Transport<Memory>, Transport<Memory>, MemoryQueue),
) -> (
    Channel<User, Memory>,
    Channel<Calculator, Memory>,
    MemoryQueue,
) {
    let user = Channel::<User, _>::new(&near, ChannelOptions::default());
    let calculator = Channel::<Calculator, _>::new(&far, ChannelOptions::default());

    Adder.attach(&calculator);

    (user, calculator, queue)
}
