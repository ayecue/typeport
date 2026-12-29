use std::path::Path;

use typedef_schema::{Schema, VersionHistory};

pub struct CoreDefinition;

impl CoreDefinition {
    pub const LAYOUT_FINGERPRINTS: [(&str, u32); 4] = [
        ("BatchHeader", 3_058_711_083),
        ("Route", 1_503_240_389),
        ("Open", 3_257_100_248),
        ("Refuse", 3_062_447_157),
    ];

    pub fn load_versions() -> VersionHistory<Schema> {
        VersionHistory::load(&Path::new(env!("DUPLEX")).join("core"))
            .expect("the core definition loads")
    }
}
