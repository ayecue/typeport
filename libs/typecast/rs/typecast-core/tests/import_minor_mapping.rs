use typecast_core::ImportMinorMapping;

#[test]
fn should_resolve_minors_inside_the_table_and_repeat_the_last_beyond_it() {
    let mapping = ImportMinorMapping(&[0, 0, 1, 3]);

    assert_eq!(mapping.resolve(0), 0);
    assert_eq!(mapping.resolve(1), 0);
    assert_eq!(mapping.resolve(2), 1);
    assert_eq!(mapping.resolve(3), 3);
    assert_eq!(mapping.resolve(4), 3);
    assert_eq!(mapping.resolve(u16::MAX), 3);
}

#[test]
fn should_keep_non_monotonic_entries_as_recorded() {
    let mapping = ImportMinorMapping(&[2, 1, 0]);

    assert_eq!(mapping.resolve(0), 2);
    assert_eq!(mapping.resolve(1), 1);
    assert_eq!(mapping.resolve(2), 0);
    assert_eq!(mapping.resolve(3), 0);
}

#[test]
fn should_fall_back_to_the_requested_minor_when_the_table_is_empty() {
    let mapping = ImportMinorMapping(&[]);

    assert_eq!(mapping.resolve(0), 0);
    assert_eq!(mapping.resolve(17), 17);
    assert_eq!(mapping.resolve(u16::MAX), u16::MAX);
}

#[test]
fn should_repeat_a_single_entry_for_every_later_minor() {
    let mapping = ImportMinorMapping(&[9]);

    assert_eq!(mapping.resolve(0), 9);
    assert_eq!(mapping.resolve(1), 9);
    assert_eq!(mapping.resolve(1_000), 9);
}
