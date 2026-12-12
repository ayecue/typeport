use duplex_core::{Channel, ChannelOptions};
use duplex_test_support::fixtures::create_credentials;
use duplex_test_support::fixtures::login_client::Member;
use duplex_test_support::fixtures::login_provider::Service;
use duplex_test_support::{Memory, MemoryQueue};

pub fn create_login_pair() -> (
    Channel<Member, Memory>,
    Channel<Service, Memory>,
    MemoryQueue,
) {
    Memory::open_pair::<Member, Service>(ChannelOptions::default(), &create_credentials())
}
