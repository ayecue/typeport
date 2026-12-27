use duplex_core::{
    Capabilities, Protocol, SecurityLevel, TransportFlavour, Version, VersionInfo, VersionStatus,
};
use duplex_test_support::fixtures::calculator_v2_provider as v2;

use crate::ProviderProtocol;

static SAMPLE_VERSIONS: &[VersionInfo] = &[
    VersionInfo {
        fingerprint: 11,
        status: duplex_core::VersionStatus::Current,
    },
    VersionInfo {
        fingerprint: 12,
        status: duplex_core::VersionStatus::Current,
    },
];

pub struct SampleProtocol;

impl Protocol for SampleProtocol {
    type Ack = String;
    type Open = String;
    type Refusal = String;

    const CHANNEL: &'static str = "sample";
    const CHANNEL_ID: u32 = 4_242;
    const FLAVOURS: &'static [TransportFlavour] = &[];
    const HANDSHAKE: bool = true;
    const REQUIRES: Capabilities = Capabilities::NONE;
    const SECURITY: SecurityLevel = SecurityLevel::None;
    const SIGNED: bool = false;
    const VERSION: Version = Version { major: 1, minor: 1 };
    const VERSIONS: &'static [VersionInfo] = SAMPLE_VERSIONS;
}

impl ProviderProtocol for SampleProtocol {
    const AUTOMATIC_ACK: Option<Self::Ack> = None;
}

pub type V2Protocol = <v2::Calculator as duplex_core::Peer>::Protocol;

pub static CUSTOM_VERSIONS: &[VersionInfo] = &[
    VersionInfo {
        fingerprint: 101,
        status: VersionStatus::Current,
    },
    VersionInfo {
        fingerprint: 102,
        status: VersionStatus::Deprecation("use minor 3"),
    },
    VersionInfo {
        fingerprint: 103,
        status: VersionStatus::Unavailable,
    },
    VersionInfo {
        fingerprint: 104,
        status: VersionStatus::Current,
    },
];
