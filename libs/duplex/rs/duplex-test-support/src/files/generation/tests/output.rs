use std::panic::catch_unwind;

use super::OutputFolder;
use crate::TempFolder;

#[test]
fn should_distinguish_empty_missing_and_unreadable_output() {
    let root = TempFolder::new(
        "duplex-output",
        [("empty", &[][..]), ("invalid", &[0xff][..])],
    );
    let output = OutputFolder::create_typescript(root.path(), "duplex-ts");

    output.verify(&root.path().join("empty"), "");

    let missing = root.path().join("missing");
    let error = catch_unwind(|| output.verify(&missing, "")).unwrap_err();

    assert_eq!(
        *error.downcast::<String>().unwrap(),
        format!(
            "{} is out of date; run `UPDATE_TS=1 cargo test -p duplex-ts`",
            missing.display()
        )
    );

    let invalid = root.path().join("invalid");
    let cause = std::fs::read_to_string(&invalid).unwrap_err();
    let error = catch_unwind(|| output.verify(&invalid, "")).unwrap_err();

    assert_eq!(
        *error.downcast::<String>().unwrap(),
        format!("{}: {cause}", invalid.display())
    );
}
