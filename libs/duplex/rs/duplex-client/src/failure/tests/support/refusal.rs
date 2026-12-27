use duplex_core::Peer;
use duplex_test_support::fixtures::login_client::Member;

pub type LoginProtocol = <Member as Peer>::Protocol;
