use duplex_core::Protocol;

use super::VersionRefusal;

pub(crate) struct RefusalDetail<Pr: Protocol> {
    pub(crate) refusal: Option<Pr::Refusal>,
    pub(crate) version: Option<VersionRefusal>,
}
