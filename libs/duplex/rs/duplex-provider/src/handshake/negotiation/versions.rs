use duplex_channel::endpoint::VersionTable;
use duplex_core::{CORE, ErrorCode, Version, VersionStatus};

use super::Candidate;
use crate::migration::MigrationTable;

pub(crate) struct Negotiation;
impl Negotiation {
    pub(crate) fn resolve(
        migrations: &MigrationTable,
        native: VersionTable,
        core: Version,
        protocol: Version,
        fingerprint: u32,
    ) -> Result<Candidate, ErrorCode> {
        let (versions, path) = if protocol.major == native.version.major {
            (native, None)
        } else {
            let path = migrations
                .find_path(protocol.major)
                .ok_or(ErrorCode::VersionMismatch)?;

            (path.versions(), Some(path))
        };

        if let Some(reason) = Self::create_refusal_reason(core, protocol, fingerprint, versions) {
            return Err(reason);
        }

        let deprecation = match versions.find_status(protocol.minor) {
            VersionStatus::Deprecation(note) => Some((protocol, note.to_owned())),
            _ => None,
        };
        let protocol = protocol.select_lower_minor(versions.version);
        let fingerprint = versions
            .find_fingerprint(protocol.minor)
            .unwrap_or_default();

        Ok(Candidate {
            core: CORE.select_lower_minor(core),
            protocol,
            path,
            session: None,
            fingerprint,
            deprecation,
        })
    }

    fn create_refusal_reason(
        core: Version,
        protocol: Version,
        fingerprint: u32,
        versions: VersionTable,
    ) -> Option<ErrorCode> {
        if core.major != CORE.major {
            return Some(ErrorCode::VersionMismatch);
        }

        if protocol.minor <= versions.version.minor
            && versions.find_fingerprint(protocol.minor) != Some(fingerprint)
        {
            return Some(ErrorCode::VersionMismatch);
        }

        if versions.find_status(protocol.minor) == VersionStatus::Unavailable {
            return Some(ErrorCode::UnsupportedVersion);
        }

        None
    }
}
