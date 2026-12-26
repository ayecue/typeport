use duplex_channel::endpoint::VersionTable;
use duplex_core::{CORE, Version};

pub(super) struct Verification;

impl Verification {
    pub(super) fn is_supported(
        versions: VersionTable,
        core: Version,
        protocol: Version,
        fingerprint: u32,
    ) -> bool {
        core.is_within(CORE)
            && protocol.is_within(versions.version)
            && versions.find_fingerprint(protocol.minor) == Some(fingerprint)
    }
}
