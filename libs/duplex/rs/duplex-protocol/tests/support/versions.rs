use duplex_protocol::Definition;
use typedef_schema::VersionHistory;

use crate::support::find_struct_fields;

pub fn collect_field_minors(
    versions: &VersionHistory<Definition>,
    major: u16,
    name: &str,
) -> Vec<u16> {
    let latest_minor = versions
        .find_major(major)
        .expect("the versions have the requested major")
        .latest();

    find_struct_fields(&latest_minor.definition, name)
        .iter()
        .map(|field| latest_minor.additions.types().resolve_field_minor(field))
        .collect()
}

pub const PROTOCOL: &str = "use core 1.0;\nprotocol P = \"p\" { client C { message Note { point: Point } } provider D {} }\n";
