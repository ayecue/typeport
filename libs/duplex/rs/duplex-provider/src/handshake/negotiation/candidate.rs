use std::rc::Rc;

use duplex_channel::endpoint::{AckControl, SessionCodec, SessionDetail, SessionProposal};
use duplex_core::Version;

use super::identity::ConnectionIdentity;
use crate::handshake::Acknowledgment;
use crate::migration::{MigrationContext, MigrationPath, MigrationSession};

pub(crate) struct Candidate {
    pub(super) core: Version,
    pub(super) protocol: Version,
    pub(super) path: Option<MigrationPath>,
    pub(super) session: Option<MigrationSession>,
    pub(super) fingerprint: u32,
    pub(super) deprecation: Option<(Version, String)>,
}

impl Candidate {
    pub(crate) fn instantiate_session(
        &mut self,
        native_version: Version,
    ) -> Option<&MigrationSession> {
        if self.session.is_none()
            && let Some(path) = self.path.take()
        {
            let context = MigrationContext {
                older_version: self.protocol,
                native_version,
            };

            self.session = Some(path.instantiate(context));
        }

        self.session.as_ref()
    }

    pub(crate) fn session(&self) -> Option<&MigrationSession> {
        self.session.as_ref()
    }

    pub(crate) fn protocol(&self) -> Version {
        self.protocol
    }

    pub(crate) fn prepare(self, payload: Vec<u8>, random: [u8; 16]) -> Acknowledgment {
        let session = self.session.or_else(|| {
            self.path.map(|path| {
                let context = MigrationContext {
                    older_version: self.protocol,
                    native_version: self.protocol,
                };

                path.instantiate(context)
            })
        });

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
                codec: session.map(|session| Rc::new(session) as Rc<dyn SessionCodec>),
                deprecation: self.deprecation,
                detail: SessionDetail::default(),
            },
        }
    }
}
