use serde_json::Value as Json;
use typedef_schema_definition::{Literal, Version};
use typedef_schema_history::{
    Entry, EntryKind, HISTORY_FOLDER, HistoryFolder, ItemMetadata, LiteralData, MajorData,
    MajorFooter, OrdinaryTag, VersionRecord,
};

use crate::support::TestFolder;

#[test]
fn should_normalize_crlf_in_the_model_hash_without_changing_other_bytes() {
    assert_eq!(
        MajorFooter::hash_model_source(b"struct A {}\r\n"),
        MajorFooter::hash_model_source(b"struct A {}\n")
    );
    assert_ne!(
        MajorFooter::hash_model_source(b"struct A {}\r\n"),
        MajorFooter::hash_model_source(b"struct A {}\n// changed\n")
    );
    assert_ne!(
        MajorFooter::hash_model_source(b"struct A {}\r\n"),
        MajorFooter::hash_model_source(b"struct A {}\r")
    );
}

#[test]
fn should_read_the_records_of_a_data_file_as_they_were_written() {
    let mut first = VersionRecord::new(
        Version::new(1, 0),
        vec![Entry::new(EntryKind::STRUCT, "Animal", vec![Json::Null])],
        None,
    );

    first.lock(None);

    let second = VersionRecord::new(
        Version::new(1, 1),
        vec![Entry::new(
            EntryKind::FIELD,
            "Animal.weight",
            vec![Json::Null, Json::Null, Json::Null],
        )],
        None,
    );
    let data = MajorData {
        major: 1,
        files: vec![first, second],
        footer: MajorFooter::default(),
    };
    let bytes = data.to_bytes();
    let file = std::env::temp_dir().join("animal.data");
    let parsed = MajorData::parse(&file, &bytes).expect("the records");

    assert_eq!(parsed, data);
    assert_eq!(parsed.to_bytes(), bytes);
    assert_eq!(parsed.major, 1);
    assert_eq!(
        parsed
            .files
            .iter()
            .map(|record| (record.version, record.lock.is_some()))
            .collect::<Vec<_>>(),
        [(Version::new(1, 0), true), (Version::new(1, 1), false)]
    );
}

#[test]
fn should_write_typed_literals_and_keep_locks_when_the_footer_changes() {
    let literal = Literal::List(vec![
        Literal::Bool(true),
        Literal::Name("Member".to_owned()),
    ]);
    let mut record = VersionRecord::new(
        Version::new(1, 0),
        vec![Entry::new(
            EntryKind::CONSTANT,
            "VALUE",
            vec![Json::Null, LiteralData::encode(&literal)],
        )],
        None,
    );

    record.lock(None);

    let data = MajorData {
        major: 1,
        files: vec![record],
        footer: MajorFooter {
            model_hash: MajorFooter::hash_model_source(b"const VALUE = [true, Member];\n"),
            items: vec![ItemMetadata {
                path: "VALUE".to_owned(),
                docs: vec!["A value.".to_owned()],
                ordinary_tags: vec![OrdinaryTag {
                    name: "hint".to_owned(),
                    value: Some(Literal::Text("documentation".to_owned())),
                }],
            }],
            ..MajorFooter::default()
        },
    };
    let bytes = data.to_bytes();
    let file = std::env::temp_dir().join("footer.data");
    let parsed = MajorData::parse(&file, &bytes).expect("format 4");

    assert_eq!(parsed, data);

    let mut rewritten = parsed.clone();

    rewritten.footer.items[0]
        .docs
        .push("More detail.".to_owned());

    let reparsed = MajorData::parse(&file, &rewritten.to_bytes()).expect("rewritten footer");

    assert_eq!(reparsed.files, data.files);
    assert_ne!(reparsed.footer, data.footer);

    let mut other_revision = data.files[0].clone();

    other_revision.encoding_revision = 1;

    assert_ne!(
        other_revision.compute_hash(None),
        data.files[0].compute_hash(None)
    );
}

#[test]
fn should_reject_a_data_file_named_after_another_major() {
    let folder = TestFolder::new("renamed");
    let history = folder.path.join(HISTORY_FOLDER);

    std::fs::create_dir(&history).expect("the history folder");

    let data = MajorData {
        major: 1,
        files: vec![VersionRecord::new(Version::new(1, 0), Vec::new(), None)],
        footer: MajorFooter::default(),
    };

    std::fs::write(history.join("2.data"), data.to_bytes()).expect("2.data");

    let error = HistoryFolder::load(&folder.path).expect_err("the major to differ");

    assert!(
        error
            .to_string()
            .ends_with("contains major 1, but its name says 2"),
        "{error}"
    );
}
