use typedef_schema_definition::{Schema, Version};
use typedef_schema_history::{
    CURRENT_ENCODING_REVISION, EntryKind, HistoryDefinition, MajorChangelog, VersionLock,
    VersionReplay,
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
    assert_eq!(
        Schema::show_footer_extension(&[]).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        Schema::show_footer_extension(&[1, 2, 3]).unwrap(),
        vec!["3 opaque bytes"]
    );
}

#[test]
fn should_render_initial_unchanged_modified_added_and_removed_versions() {
    let initial = VersionReplay {
        version: Version::new(1, 0),
        entries: Schema::parse("struct Point { x: u32 }")
            .unwrap()
            .to_entries(),
        lock: Some(VersionLock { hash: 0 }),
        migration: None,
        encoding_revision: CURRENT_ENCODING_REVISION,
    };
    let unchanged = VersionReplay {
        version: Version::new(1, 1),
        lock: Some(VersionLock { hash: 1 }),
        ..initial.clone()
    };
    let open = VersionReplay {
        version: Version::new(1, 2),
        entries: Schema::parse("struct Origin {} struct Point extends Origin { y: i32 }")
            .unwrap()
            .to_entries(),
        lock: None,
        migration: None,
        encoding_revision: CURRENT_ENCODING_REVISION,
    };
    let mut changelog = MajorChangelog::new(1);

    changelog.add_version::<Schema>(None, &initial);
    changelog.add_version::<Schema>(Some(&initial), &unchanged);
    changelog.add_version::<Schema>(Some(&unchanged), &open);

    let text = changelog.into_text();

    assert!(text.contains("# 1.0\n\n+ struct Point\n"), "{text}");
    assert!(text.contains("# 1.1\n\nno changes\n"), "{text}");
    assert!(text.contains("# 1.2 (open)\n"), "{text}");
    assert!(text.contains("- field Point.x\n"), "{text}");
    assert!(text.contains("~ struct Point\n"), "{text}");
    assert!(text.contains("+ field Point.y\n"), "{text}");
}
