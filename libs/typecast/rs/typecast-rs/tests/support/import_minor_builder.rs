use typedef_schema::{Schema, Version, VersionHistory};
use typedef_test_support::TempRoot;

const LEVEL_1_0: &str = "enum Level { Warning, Error }\nstruct Limit { level: Level }";
const LEVEL_1_1: &str =
    "enum Level { Warning, Error, Fatal }\nstruct Limit { level: Level, tag: u8 = 0 }";
const SETTINGS_LOCAL: &str = "use level 1.0;\nstruct Local { x: u8 }\nstruct S { limit: Limit, items: list<Limit>, local: Local, count: u32 }";
const SETTINGS_NEWER: &str = "use level 1.1;\nstruct Local { x: u8 }\nstruct S { limit: Limit, items: list<Limit>, local: Local, count: u32 }";

pub struct Settings;

impl Settings {
    pub fn build(versions: &[(Version, &str)]) -> VersionHistory<Schema> {
        let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

        root.record_schema("level", &[("1.0", LEVEL_1_0), ("1.1", LEVEL_1_1)]);

        root.library()
            .build_versions::<Schema>("settings", versions)
            .expect("the importer versions build")
    }

    pub fn build_with_minor_shift() -> VersionHistory<Schema> {
        Self::build(&[
            (Version::new(1, 0), SETTINGS_LOCAL),
            (Version::new(1, 1), SETTINGS_LOCAL),
            (Version::new(1, 2), SETTINGS_NEWER),
        ])
    }
}
