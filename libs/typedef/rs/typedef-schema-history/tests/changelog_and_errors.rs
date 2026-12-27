use typedef_schema_definition::{Schema, Version};
use typedef_schema_history::{
    Entry, EntryKind, HistoryDefinition, MajorChangelog, VersionReplay,
};

#[test]
fn should_format_and_parse_changelog_filenames_and_describe_entry_kinds() {
    assert_eq!(MajorChangelog::file_name(0), "0.notes");
    assert_eq!(MajorChangelog::file_name(12), "12.notes");
    assert_eq!(MajorChangelog::parse_file_name("3.notes"), Some(3));
    assert_eq!(MajorChangelog::parse_file_name("3.txt"), None);
    assert_eq!(MajorChangelog::parse_file_name("abc.notes"), None);
    assert_eq!(MajorChangelog::parse_file_name("notes"), None);

    assert_eq!(Schema::describe_kind(EntryKind::STRUCT), "struct");
    assert_eq!(Schema::describe_kind(EntryKind::UNION), "union");
    assert_eq!(Schema::describe_kind(EntryKind::ENUMERATION), "enum");
    assert_eq!(Schema::describe_kind(EntryKind::FIELD), "field");
    assert_eq!(Schema::describe_kind(EntryKind::VARIANT), "variant");
    assert_eq!(Schema::describe_kind(EntryKind::MEMBER), "member");
    assert_eq!(Schema::describe_kind(EntryKind::CONSTANT), "const");
    assert_eq!(Schema::describe_kind(EntryKind::IMPORT), "import");
    assert_eq!(Schema::describe_kind(EntryKind::TAG_DECLARATION), "tag");
    assert_eq!(Schema::describe_kind(EntryKind::TAG_VALUE), "tag value");
    assert!(Schema::show_footer_extension(&[]).unwrap().is_empty());
    assert_eq!(
        Schema::show_footer_extension(&[1, 2, 3]).unwrap(),
        vec!["3 opaque bytes"]
    );
}

#[test]
fn should_render_initial_unchanged_modified_added_and_removed_versions() {
    let v0_entries = vec![
        Entry {
            kind: EntryKind::STRUCT,
            path: "Point".to_owned(),
            attributes: vec![("tag".to_owned(), "v0".to_owned())],
        },
        Entry {
            kind: EntryKind::FIELD,
            path: "Point.x".to_owned(),
            attributes: vec![("type".to_owned(), "u32".to_owned())],
        },
    ];
    let v1_entries = vec![
        Entry {
            kind: EntryKind::STRUCT,
            path: "Point".to_owned(),
            attributes: vec![("tag".to_owned(), "v1".to_owned())],
        },
        Entry {
            kind: EntryKind::FIELD,
            path: "Point.y".to_owned(),
            attributes: vec![("type".to_owned(), "i32".to_owned())],
        },
    ];

    let v0 = VersionReplay {
        version: Version::new(1, 0),
        entries: v0_entries.clone(),
        lock: Some([0; 32]),
        migration: None,
    };
    let v0_same = VersionReplay {
        version: Version::new(1, 1),
        entries: v0_entries,
        lock: Some([1; 32]),
        migration: None,
    };
    let v2_open = VersionReplay {
        version: Version::new(1, 2),
        entries: v1_entries,
        lock: None,
        migration: None,
    };

    let mut changelog = MajorChangelog::new(1);
    changelog.add_version::<Schema>(None, &v0);
    changelog.add_version::<Schema>(Some(&v0), &v0_same);
    changelog.add_version::<Schema>(Some(&v0_same), &v2_open);

    let text = changelog.into_text();
    assert!(text.contains("# 1.0\n\n+ struct Point\n"), "{text}");
    assert!(text.contains("# 1.1\n\nno changes\n"), "{text}");
    assert!(text.contains("# 1.2 (open)\n"), "{text}");
    assert!(text.contains("- field Point.x\n"), "{text}");
    assert!(text.contains("~ struct Point\n"), "{text}");
    assert!(text.contains("+ field Point.y\n"), "{text}");
}
