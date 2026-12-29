use crate::{Version, VersionInfo, VersionStatus, VersionTable};

#[test]
fn should_look_up_fingerprints_and_statuses_with_bounds_defaults() {
    static VERSIONS: [VersionInfo; 3] = [
        VersionInfo {
            fingerprint: 111,
            status: VersionStatus::Current,
        },
        VersionInfo {
            fingerprint: 222,
            status: VersionStatus::Deprecation("use 1.2"),
        },
        VersionInfo {
            fingerprint: 333,
            status: VersionStatus::Unavailable,
        },
    ];
    let table = VersionTable {
        version: Version { major: 1, minor: 2 },
        versions: &VERSIONS,
    };

    assert_eq!(table.find_fingerprint(0), Some(111));
    assert_eq!(table.find_fingerprint(1), Some(222));
    assert_eq!(table.find_fingerprint(2), Some(333));
    assert_eq!(table.find_fingerprint(3), None);
    assert_eq!(table.find_fingerprint(u16::MAX), None);

    assert_eq!(table.find_status(0), VersionStatus::Current);
    assert_eq!(table.find_status(1), VersionStatus::Deprecation("use 1.2"));
    assert_eq!(table.find_status(2), VersionStatus::Unavailable);
    assert_eq!(table.find_status(3), VersionStatus::Current);
    assert_eq!(table.find_status(u16::MAX), VersionStatus::Current);
}
