use duplex_core::{
    Capabilities, ClientSide, MessageRequirementTable, Peer, Protocol, ProviderSide, SecurityLevel,
    TransportFlavour, Version, VersionInfo,
};

pub struct TestProtocol;

impl Protocol for TestProtocol {
    type Ack = ();
    type Open = ();
    type Refusal = ();

    const CHANNEL: &'static str = "batch";
    const CHANNEL_ID: u32 = 1;
    const FLAVOURS: &'static [TransportFlavour] = &[];
    const HANDSHAKE: bool = false;
    const REQUIRES: Capabilities = Capabilities::NONE;
    const SECURITY: SecurityLevel = SecurityLevel::None;
    const SIGNED: bool = false;
    const VERSION: Version = Version { major: 2, minor: 3 };
    const VERSIONS: &'static [VersionInfo] = &[];
}

pub type ClientPeer = Client<2>;
pub type EmptyClientPeer = Client<0>;

pub struct Client<const MESSAGES: usize>;
pub struct Provider<const MESSAGES: usize>;

impl<const MESSAGES: usize> Peer for Client<MESSAGES> {
    type Protocol = TestProtocol;
    type Remote = Provider<MESSAGES>;
    type Side = ClientSide;

    const SEND_REQUIREMENTS: &'static [&'static MessageRequirementTable] =
        &[&MessageRequirementTable::NONE; MESSAGES];
}

impl<const MESSAGES: usize> Peer for Provider<MESSAGES> {
    type Protocol = TestProtocol;
    type Remote = Client<MESSAGES>;
    type Side = ProviderSide;
}
