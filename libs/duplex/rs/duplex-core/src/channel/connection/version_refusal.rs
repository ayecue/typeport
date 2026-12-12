use std::fmt;

use crate::definition::{CORE, ErrorCode, Version};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRefusal {
    pub provider: Version,
    pub client: Version,
    pub provider_majors: Vec<u16>,
    pub subject: VersionSubject,
    pub conflict: VersionConflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionSubject {
    Protocol,
    Core,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionConflict {
    OlderProvider,
    NewerProvider,
    DefinitionDifference,
}

impl VersionRefusal {
    pub(crate) fn create(
        reason: ErrorCode,
        provider_core: Version,
        provider: Version,
        provider_majors: &[u16],
        client: Version,
    ) -> Option<Self> {
        if !matches!(
            reason,
            ErrorCode::VersionMismatch | ErrorCode::UnsupportedVersion
        ) {
            return None;
        }

        let (subject, provider, client) = if provider_core.major == CORE.major {
            (VersionSubject::Protocol, provider, client)
        } else {
            (VersionSubject::Core, provider_core, CORE)
        };
        let accepts_client_major = provider.major == client.major
            || (subject == VersionSubject::Protocol && provider_majors.contains(&client.major));
        let conflict = if reason == ErrorCode::UnsupportedVersion {
            VersionConflict::NewerProvider
        } else if accepts_client_major {
            VersionConflict::DefinitionDifference
        } else if provider.major < client.major {
            VersionConflict::OlderProvider
        } else {
            VersionConflict::NewerProvider
        };

        Some(Self {
            provider,
            client,
            provider_majors: provider_majors.to_vec(),
            subject,
            conflict,
        })
    }

    #[must_use]
    pub fn is_provider_update(&self) -> bool {
        self.conflict == VersionConflict::OlderProvider
    }
}

impl fmt::Display for VersionRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            provider, client, ..
        } = self;
        let core = match self.subject {
            VersionSubject::Protocol => "",
            VersionSubject::Core => "'s duplex core",
        };

        let requirement = if provider.major == client.major {
            format!("{}.{}", client.major, client.minor)
        } else {
            format!("{}.x", client.major)
        };

        match self.conflict {
            VersionConflict::OlderProvider | VersionConflict::NewerProvider => write!(
                formatter,
                "The provider{core} is at version {}.{} which does not satisfy the client requirement of \
                 {requirement}. Please update the {}.",
                provider.major,
                provider.minor,
                if self.is_provider_update() {
                    "provider"
                } else {
                    "client"
                }
            ),
            VersionConflict::DefinitionDifference if provider == client => write!(
                formatter,
                "The provider{core} and the client are both at version {}.{} but their definitions differ; rebuild \
                 one of them.",
                provider.major, provider.minor
            ),
            VersionConflict::DefinitionDifference => write!(
                formatter,
                "The provider{core} at version {}.{} accepts the client's version {}.{} but their definitions of it \
                 differ; rebuild one of them.",
                provider.major, provider.minor, client.major, client.minor
            ),
        }
    }
}
