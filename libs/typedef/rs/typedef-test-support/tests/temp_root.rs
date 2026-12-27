use typedef_test_support::TempRoot;

#[test]
fn should_remove_only_the_owned_directory() {
    let parent = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let existing = parent.write(
        &format!("typeport-{}-0/input", std::process::id()),
        "existing",
    );
    let first = TempRoot::new(parent.path());
    let second = TempRoot::new(parent.path());
    let output = first.write("data/first", "first");
    let other = second.write("data/second", "second");
    let path = first.path().to_owned();

    assert_ne!(path, second.path());
    assert_eq!(std::fs::read_to_string(output).unwrap(), "first");
    drop(first);
    assert!(!path.exists());
    assert_eq!(std::fs::read_to_string(existing).unwrap(), "existing");
    assert_eq!(std::fs::read_to_string(other).unwrap(), "second");
}
