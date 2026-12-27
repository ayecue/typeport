use crate::Version;

#[test]
fn should_check_minor_compatibility_within_one_major_only() {
    let current = Version { major: 2, minor: 3 };

    assert!(Version { major: 2, minor: 0 }.is_within(current));
    assert!(current.is_within(current));
    assert!(!Version { major: 2, minor: 4 }.is_within(current));
    assert!(!Version { major: 1, minor: 3 }.is_within(current));
    assert!(!Version { major: 3, minor: 0 }.is_within(current));
}

#[test]
fn should_select_lower_minor_without_changing_self_major() {
    let selected =
        Version { major: 2, minor: 5 }.select_lower_minor(Version { major: 9, minor: 3 });
    let unchanged =
        Version { major: 4, minor: 1 }.select_lower_minor(Version { major: 4, minor: 7 });

    assert_eq!(selected, Version { major: 2, minor: 3 });
    assert_eq!(unchanged, Version { major: 4, minor: 1 });
}
