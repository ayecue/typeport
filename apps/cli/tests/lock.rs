use std::path::PathBuf;

use crate::support::command::Typeport;

#[test]
fn should_validate_all_histories_before_locking_imports() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/preflight");
    let _ = std::fs::remove_dir_all(&project);

    for (name, source) in [
        ("dependency", "struct Value { number: u32 }"),
        ("local", "use dependency 1.0; struct Local { value: Value }"),
        ("sibling", "struct Sibling {}"),
    ] {
        std::fs::create_dir_all(project.join(name)).unwrap();
        std::fs::write(project.join(name).join("model.schema"), source).unwrap();

        let output = Typeport::run_in(&project, &["commit", "--confirmed", name]);

        assert!(
            output.status.success(),
            "{}",
            Typeport::read_errors(&output)
        );
    }

    let dependency = project.join("dependency/.history/1.data");
    let before = std::fs::read(&dependency).unwrap();

    for name in ["local", "sibling"] {
        let path = project.join(name).join("model.schema");
        let source = std::fs::read_to_string(&path).unwrap();

        std::fs::write(&path, format!("{source}\nstruct Added {{}}")).unwrap();

        let output = Typeport::run_in(&project, &["lock", "--with-imports", "local", "sibling"]);

        assert!(!output.status.success());
        assert_eq!(std::fs::read(&dependency).unwrap(), before);
        std::fs::write(&path, source).unwrap();
    }

    let output = Typeport::run_in(
        &project,
        &["lock", "--with-imports", "local", "dependency", "sibling"],
    );

    assert!(
        output.status.success(),
        "{}",
        Typeport::read_errors(&output)
    );
    assert_ne!(std::fs::read(&dependency).unwrap(), before);
}
