use typedef_schema::{EntryKind, Rename, Schema, VersionMigration};

const OLDER: &str = "enum Channel { Screen, Log }\nstruct Limits { lines: u32 }\nstruct World { seed: string, port: u16 = 1, limits: Limits, channels: list<Channel> }\nstruct Pair { a: i64, b: i64 }";
const NEWER: &str = "enum Channel { Screen, Journal, Remote }\nstruct Limits { lines: u32 }\nstruct Daemon { seed: string, daemon_port: u16 = 2, idle: u32 = 600, limits: Limits, channels: list<Channel> }\nstruct Sum { terms: list<i64> }";

pub fn create_rename(kind: EntryKind, path: &str, previous_name: &str) -> Rename {
    Rename {
        kind,
        path: path.to_owned(),
        previous_name: previous_name.to_owned(),
    }
}

pub fn create_rules() -> VersionMigration {
    VersionMigration {
        renames: vec![
            create_rename(EntryKind::MEMBER, "Channel.Journal", "Log"),
            create_rename(EntryKind::STRUCT, "Daemon", "World"),
            create_rename(EntryKind::FIELD, "Daemon.daemon_port", "port"),
            create_rename(EntryKind::STRUCT, "Sum", "Pair"),
        ],
        ..VersionMigration::default()
    }
}

/// The newer schema has the previous names of `create_rules`.
pub fn parse_pair() -> (Schema, Schema, VersionMigration) {
    let rules = create_rules();
    let mut newer = Schema::parse(NEWER).unwrap();

    rules.apply_renames(&mut newer).unwrap();

    (Schema::parse(OLDER).unwrap(), newer, rules)
}
