use std::path::Path;

use typedef_schema::{Schema, VersionHistory};

pub struct CoreDefinition;

impl CoreDefinition {
    pub const LAYOUT_FINGERPRINTS: [(&str, u32); 4] = [
        ("BatchHeader", 1_591_356_387),
        ("Route", 3_445_261_949),
        ("Open", 2_723_582_384),
        ("Refuse", 3_895_813_661),
    ];

    pub fn load_versions() -> VersionHistory<Schema> {
        VersionHistory::load(&Path::new(env!("DUPLEX")).join("core"))
            .expect("the core definition loads")
    }
}
