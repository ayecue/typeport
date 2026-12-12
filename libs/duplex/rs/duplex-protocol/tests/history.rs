use std::path::Path;

use duplex_protocol::{Definition, ProtocolAdditionTable, ProtocolEntryReader, Status};
use typedef_schema::{
    CommitAction, HistoryDefinition, MajorFooter, MigrationResponseTable, ResponseSection,
    SchemaLibrary, Version, VersionHistory, VersionedDefinition,
};

use crate::support::folders::{
    DUPLEX_DEFINITIONS, EXTERNAL_FOLDERS, collect_definition_folders, create_library,
};
use crate::support::history::{
    PING_1_0, PING_CHANNEL, PING_DEPRECATION, PING_TIMEOUT, ProtocolFolder,
};

#[test]
fn should_read_every_protocol_version_without_source() {
    let mut folder_paths = Vec::new();

    for folder in DUPLEX_DEFINITIONS {
        collect_definition_folders(&Path::new(env!("DUPLEX")).join(folder), &mut folder_paths);
    }

    folder_paths.extend(EXTERNAL_FOLDERS.map(|folder| Path::new(env!("DUPLEX_TS")).join(folder)));

    for folder in &folder_paths {
        let history = create_library(folder)
            .load::<Definition>(folder)
            .expect("the folder to load");

        for version in history.versions() {
            let name = format!("{} {}", folder.display(), version.version);
            let entries = version.definition.to_entries();
            let footer = MajorFooter::default();
            let mut direct_library = create_library(folder);
            let direct = ProtocolEntryReader::new(&entries, &footer, &footer)
                .read(version.version, &mut direct_library)
                .unwrap_or_else(|error| panic!("{name}: direct read: {error}"));

            assert_eq!(direct.to_entries(), entries, "{name}: direct entries");
            assert_eq!(
                direct.compute_fingerprint(&ProtocolAdditionTable::default()),
                version
                    .definition
                    .compute_fingerprint(&ProtocolAdditionTable::default()),
                "{name}: direct fingerprint"
            );
        }
    }
}

#[test]
fn should_read_all_version_statuses_from_the_newest_footer() {
    let source = Definition::parse(PING_1_0).expect("the protocol");
    let entries = source.to_entries();
    let statuses = vec![
        (Version::new(1, 0), Status::Current),
        (
            Version::new(1, 1),
            Status::Deprecation("use Ping2".to_owned()),
        ),
        (Version::new(2, 0), Status::Unavailable),
    ];
    let footer = MajorFooter {
        extension: Status::encode_footer_extension(&statuses),
        ..MajorFooter::default()
    };
    let mut library = SchemaLibrary::default();
    let direct = ProtocolEntryReader::new(&entries, &footer, &footer)
        .read(Version::new(1, 1), &mut library)
        .expect("the direct definition");

    assert_eq!(direct.version_statuses(), statuses);
    assert_eq!(
        direct.status(),
        &Status::Deprecation("use Ping2".to_owned())
    );
}

#[test]
fn should_refresh_only_the_newest_major_footer_with_all_statuses() {
    let folder = ProtocolFolder::new("footer-statuses", PING_1_0);
    let mut ping = folder.load();

    ping.commit(&MigrationResponseTable::default())
        .expect("1.0 to commit");
    ping.lock().expect("1.0 to lock");

    let first_footer = ping.history().footer(1).cloned();

    folder.write_model(PING_CHANNEL);

    let mut ping = folder.load();
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Down, "conversion", "unavailable");
    ping.commit(&responses).expect("2.0 to commit");
    ping.lock().expect("2.0 to lock");
    assert_eq!(ping.history().footer(1).cloned(), first_footer);

    let second_footer = ping.history().footer(2).cloned();
    let source = PING_CHANNEL.replacen(
        "use core 1.0;",
        "use core 1.0;\ndeprecated 1.0 \"use 2.0\";",
        1,
    );

    folder.write_model(&source);

    let mut ping = folder.load();

    assert_eq!(ping.plan_commit(), CommitAction::NoChange);
    ping.commit(&MigrationResponseTable::default())
        .expect("the newest footer to refresh");
    assert_eq!(ping.history().footer(1).cloned(), first_footer);
    assert_ne!(ping.history().footer(2).cloned(), second_footer);

    let versions = VersionHistory::<Definition>::load(&folder.path).expect("data-only loading");

    assert_eq!(versions.versions().len(), 2);
    assert_eq!(
        versions.versions()[0].definition.status(),
        &Status::Deprecation("use 2.0".to_owned())
    );
    assert_eq!(
        versions.versions()[0].definition.version_statuses().len(),
        2
    );
    assert_eq!(
        versions.versions()[1].definition.version_statuses().len(),
        2
    );
}

#[test]
fn should_record_a_changed_message_setting_as_a_minor() {
    let folder = ProtocolFolder::new("settings", PING_1_0);
    let mut ping = folder.load();

    ping.commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    ping.lock().expect("1.0 to lock");
    folder.write_model(PING_TIMEOUT);

    let mut ping = folder.load();
    let draft = ping.draft().expect("a draft minor").clone();

    assert_eq!(draft.version, Version::new(1, 1));
    assert_eq!(
        draft
            .entries
            .iter()
            .map(|entry| entry.to_json().to_string())
            .collect::<Vec<_>>(),
        [r#"[22,"provider.Ping",9000,null]"#]
    );
    ping.commit(&MigrationResponseTable::default())
        .expect("1.1 to be written");
    ping.lock().expect("1.1 to lock");
    folder.write_model(PING_DEPRECATION);

    let ping_history = folder.load();
    let versions = ping_history
        .resolve_versions(&mut SchemaLibrary::default())
        .expect("the versions");
    let timeouts: Vec<_> = versions
        .versions()
        .iter()
        .map(|version| {
            let protocol = version.definition.protocol().expect("a protocol");

            protocol.messages()[0].timeout
        })
        .collect();

    assert_eq!(ping_history.draft(), None);
    assert_eq!(timeouts, [Some(5000), Some(9000)]);
    assert_eq!(
        versions
            .versions()
            .iter()
            .map(|version| version.definition.status().clone())
            .collect::<Vec<_>>(),
        [Status::Deprecation("use 1.1".to_owned()), Status::Current]
    );
}

#[test]
fn should_require_a_major_for_a_changed_channel() {
    let folder = ProtocolFolder::new("channel", PING_TIMEOUT);
    let mut ping = folder.load();

    ping.commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    ping.lock().expect("1.0 to lock");
    folder.write_model(PING_CHANNEL);

    let ping_history = folder.load();
    let draft = ping_history.draft().expect("a draft major");

    assert_eq!(draft.version, Version::new(2, 0));
    assert_eq!(
        draft.reason.as_deref(),
        Some("changes the channel from \"p\"")
    );
}
