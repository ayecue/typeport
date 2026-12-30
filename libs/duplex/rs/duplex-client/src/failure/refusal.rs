use std::fmt;

use duplex_core::{CORE, ErrorCode, Version};

use super::{VersionConflict, VersionSubject};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRefusal {
    pub provider: Version,
    pub client: Version,
    pub provider_majors: Vec<u16>,
    pub subject: VersionSubject,
    pub conflict: VersionConflict,
}

impl VersionRefusal {
    /// Describes a refusal caused by a version, from the details in the `Refuse`.
    pub(crate) fn from_refusal(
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

    /// Without a `Refuse`, only the core major of the provider is known: the minor is 0 and `provider_majors` is empty.
    pub(crate) fn from_core(provider_core: u8) -> Option<Self> {
        let major = u16::from(provider_core);

        if major == 0 || major == CORE.major {
            return None;
        }

        Some(Self {
            provider: Version { major, minor: 0 },
            client: CORE,
            provider_majors: Vec::new(),
            subject: VersionSubject::Core,
            conflict: if major < CORE.major {
                VersionConflict::OlderProvider
            } else {
                VersionConflict::NewerProvider
            },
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

#[cfg(test)]
#[path = "tests/refusal.rs"]
mod tests;
