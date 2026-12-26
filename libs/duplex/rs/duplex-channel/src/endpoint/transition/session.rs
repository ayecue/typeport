use std::rc::Rc;

use duplex_core::Version;

use crate::endpoint::{SessionCodec, SessionDetail};

#[derive(Clone, Default)]
pub struct SessionProposal {
    pub codec: Option<Rc<dyn SessionCodec>>,
    pub deprecation: Option<(Version, String)>,
    pub detail: SessionDetail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commit {
    /// The session was installed. A callback can already have ended it.
    Installed,
    /// The attempt ended or was replaced before the commit. Nothing was sent.
    Stale,
    /// The attempt is still current and needs writer capacity.
    WaitForCapacity,
    /// The `Ack` could not be encoded. The attempt is still current.
    EncodingFailure,
}
