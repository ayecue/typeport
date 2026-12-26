use std::rc::Rc;

use duplex_channel::endpoint::{AckControl, SessionCodec, SessionDetail, SessionProposal};
use duplex_core::Version;

use super::identity::ConnectionIdentity;
use crate::handshake::Acknowledgment;
use crate::migration::MigrationPath;

pub(crate) struct Candidate {
    pub(super) core: Version,
    pub(super) protocol: Version,
    pub(super) path: Option<MigrationPath>,
    pub(super) fingerprint: u32,
    pub(super) deprecation: Option<(Version, String)>,
}

impl Candidate {
    pub(crate) fn prepare(self, payload: Vec<u8>, random: [u8; 16]) -> Acknowledgment {
        Acknowledgment {
            control: Rc::new(AckControl {
                connection: ConnectionIdentity::derive_id(random),
                core: self.core,
                protocol: self.protocol,
                fingerprint: self.fingerprint,
                deprecation: self.deprecation.as_ref().map(|(_, note)| note.clone()),
                payload,
            }),
            proposal: SessionProposal {
                codec: self.path.map(|path| Rc::new(path) as Rc<dyn SessionCodec>),
                deprecation: self.deprecation,
                detail: SessionDetail::default(),
            },
        }
    }
}
