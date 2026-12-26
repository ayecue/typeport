use duplex_protocol::{Definition, Plan};
use typedef_schema::{Version, VersionHistory, VersionHistoryError};

use super::definition::ProtocolFixture;

pub const PROTOCOL: &str = "use core 1.0;\nprotocol P = \"p\" { client C { message Note { point: Point } } provider D {} }\n";

pub struct VersionFixture;

impl VersionFixture {
    pub fn build_history(
        sources: &[(u16, u16, &str)],
    ) -> Result<VersionHistory<Definition>, VersionHistoryError> {
        let sources: Vec<(Version, &str)> = sources
            .iter()
            .map(|&(major, minor, source)| (Version::new(major, minor), source))
            .collect();

        VersionHistory::<Definition>::from_sources("test", &sources)
    }

    pub fn build_plan(versions: &VersionHistory<Definition>) -> Plan<'_> {
        Plan::new(versions.find_major(1).expect("the versions have major 1"))
    }

    pub fn collect_field_minors(
        versions: &VersionHistory<Definition>,
        major: u16,
        name: &str,
    ) -> Vec<u16> {
        let latest_minor = versions
            .find_major(major)
            .expect("the versions have the requested major")
            .latest();

        ProtocolFixture::find_struct_fields(&latest_minor.definition, name)
            .iter()
            .map(|field| latest_minor.additions.types().resolve_field_minor(field))
            .collect()
    }
}
