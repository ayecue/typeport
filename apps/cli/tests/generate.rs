use std::path::PathBuf;

use crate::support::command::Typeport;
#[cfg(any(feature = "ts", feature = "cs", feature = "greyscript"))]
use crate::support::fixture::Fixture;

#[cfg(feature = "ts")]
#[test]
fn should_reject_conflicting_targets_before_writing() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/conflict");
    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).unwrap();

    let target = |codec: &str, output: &str| {
        format!(
            "[[target]]\nlanguage = \"ts\"\nfolders = [{:?}]\noutput = \"{output}\"\ncodecs = [\"{codec}\"]\n",
            Fixture::find("tests/typedef/fixtures/gauge"),
        )
    };

    std::fs::write(
        project.join("typeport.toml"),
        target("json", "out") + &target("binary", "unused/../out"),
    )
    .unwrap();
    for args in [&["generate"][..], &["generate", "--check"]] {
        let output = Typeport::run_in(&project, args);

        assert!(!output.status.success());
        assert!(
            Typeport::read_errors(&output).contains("gauge.ts: conflicting output"),
            "{}",
            Typeport::read_errors(&output)
        );
        assert!(!project.join("out").exists());
    }

    std::fs::write(
        project.join("typeport.toml"),
        target("json", "out").repeat(2),
    )
    .unwrap();

    let output = Typeport::run_in(&project, &["generate"]);

    assert!(
        output.status.success(),
        "{}",
        Typeport::read_errors(&output)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).lines().count(), 1);
}

#[cfg(feature = "ts")]
#[test]
fn should_generate_the_targets_of_typeport_toml_and_check_them() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/project");

    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).expect("the project folder is created");
    std::fs::write(
        project.join("typeport.toml"),
        format!(
            "[[target]]\nlanguage = \"ts\"\nfolders = [{gauge:?}, {ruler:?}]\noutput = \"generated\"\ncodecs = [\"json\"]\n",
            gauge = Fixture::find("tests/typedef/fixtures/gauge"),
            ruler = Fixture::find("tests/typedef/fixtures/ruler"),
        ),
    )
    .expect("the configuration is written");

    let generate = Typeport::run_in(&project, &["generate"]);
    let file = project.join("generated/gauge.ts");

    assert!(
        generate.status.success(),
        "{}",
        Typeport::read_errors(&generate)
    );
    assert!(
        std::fs::read_to_string(&file)
            .expect("the module is written")
            .contains("from \"./ruler.js\"")
    );
    assert!(
        Typeport::run_in(&project, &["generate", "--check"])
            .status
            .success()
    );

    std::fs::write(&file, "stale").expect("the edit");

    let check = Typeport::run_in(&project, &["generate", "--check"]);

    assert!(!check.status.success());
    assert!(
        Typeport::read_errors(&check).contains("run `typeport generate` to update 1 file(s)"),
        "{}",
        Typeport::read_errors(&check)
    );
}

#[test]
fn should_support_help_version_and_report_missing_config() {
    let empty = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/empty");
    let _ = std::fs::remove_dir_all(&empty);

    std::fs::create_dir_all(&empty).unwrap();

    let help = Typeport::run_in(&empty, &["--help"]);

    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage:"));

    let version = Typeport::run_in(&empty, &["--version"]);

    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("typeport"));

    let missing = Typeport::run_in(&empty, &["generate"]);

    assert!(!missing.status.success());
    assert!(
        !Typeport::read_errors(&missing).is_empty(),
        "missing config should explain the error"
    );
}

#[cfg(all(feature = "ts", feature = "cs", feature = "rs"))]
#[test]
fn should_report_an_unsupported_encoding_revision() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/revision");
    let protocol = Fixture::find("tests/duplex/fixtures/beacon");
    let protocol = protocol.to_str().unwrap();

    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).unwrap();
    for language in ["ts", "cs", "rs"] {
        let generate = |flags: &[&str]| {
            let command = ["generate", language, protocol, "--role", "provider"];

            Typeport::run_in(&project, &[&command, flags].concat())
        };

        for flags in [
            &["--major", "1"][..],
            &["--migrations"],
            &["--migrations", "--migration-mode", "types"],
        ] {
            let output = generate(flags);

            assert_eq!(output.status.code(), Some(1), "{language} {flags:?}");
            assert_eq!(
                Typeport::read_errors(&output).trim_end(),
                "beacon 1.0: binary encoding revision 0 is not supported; only revision 1 is available",
                "{language} {flags:?}"
            );
        }

        let newest = generate(&[]);

        assert!(
            newest.status.success(),
            "{language}: {}",
            Typeport::read_errors(&newest)
        );
    }
}

#[cfg(feature = "cs")]
#[test]
fn should_generate_both_roles_together_and_check_before_writing() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/cs-roles");
    let protocol = Fixture::find("tests/duplex/fixtures/calculator");
    let config = project.join("typeport.toml");
    let target = |role: &str| {
        format!(
            "[[target]]\nlanguage = \"cs\"\nfolders = [{protocol:?}]\noutput = \"generated\"\nmajor = 1\nrole = \"{role}\"\n[target.options]\nnamespace = \"Game.{{Name}}\"\n"
        )
    };

    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(&config, target("client") + &target("provider")).unwrap();

    let output = Typeport::run_in(&project, &["generate"]);

    assert!(
        output.status.success(),
        "{}",
        Typeport::read_errors(&output)
    );
    for role in ["Client", "Provider"] {
        let file = project.join(format!("generated/Calculator.{role}.g.cs"));
        let text = std::fs::read_to_string(file).unwrap();

        assert!(text.contains(&format!("namespace Game.Calculator.{role};")));
        assert!(text.contains(&format!("Generated{role}Code_1_0")));
        assert!(text.contains("GeneratedCode_1_0"));
        assert!(text.contains("public Add(long a, long b)"));
    }

    assert!(
        Typeport::run_in(&project, &["generate", "--check"])
            .status
            .success()
    );

    let migration = Typeport::run_in(&project, &["generate", "--major", "2", "--migrations"]);

    assert!(
        migration.status.success(),
        "{}",
        Typeport::read_errors(&migration)
    );
    assert!(project.join("generated/Calculator.V1.Client.g.cs").exists());
    assert!(
        project
            .join("generated/Calculator.V1.Provider.g.cs")
            .exists()
    );
    assert!(
        project
            .join("generated/Calculator.V1.Provider.Migration.g.cs")
            .exists()
    );

    let conflict = Typeport::run_in(
        &project,
        &["generate", "--option", "protocol_file=both.g.cs"],
    );

    assert!(!conflict.status.success());
    assert!(Typeport::read_errors(&conflict).contains("conflicting output"));
    assert!(!project.join("generated/both.g.cs").exists());
}

#[cfg(feature = "cs")]
#[test]
fn should_set_language_options_from_flags() {
    let output_folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/options");

    let _ = std::fs::remove_dir_all(&output_folder);

    let output = Typeport::run(&[
        "generate",
        "cs",
        &Fixture::find("tests/typedef/fixtures/gauge")
            .display()
            .to_string(),
        "--codec",
        "binary",
        "--option",
        "namespace=App.{Name}",
        "--out",
        &output_folder.display().to_string(),
    ]);

    assert!(
        output.status.success(),
        "{}",
        Typeport::read_errors(&output)
    );

    let text =
        std::fs::read_to_string(output_folder.join("Gauge.g.cs")).expect("the file is written");

    assert!(text.contains("namespace App.Gauge;"), "{text}");
    assert!(text.contains("using App.Ruler;"), "{text}");
}

#[cfg(feature = "greyscript")]
#[test]
fn should_generate_greyscript_codecs_of_typeport_toml() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/greyscript");

    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).expect("the project folder is created");
    std::fs::write(
        project.join("typeport.toml"),
        format!(
            "[[target]]\nlanguage = \"greyscript\"\nfolders = [{minors:?}]\noutput = \"codecs\"\ncodecs = [\"termbase\"]\n\n\
             [target.options]\nencoders = [\"Shape\"]\ndecoders = [\"Report\"]\n",
            minors = Fixture::find("tests/typecast/fixtures/minors"),
        ),
    )
    .expect("the configuration is written");

    let generate = Typeport::run_in(&project, &["generate"]);

    assert!(
        generate.status.success(),
        "{}",
        Typeport::read_errors(&generate)
    );

    let text =
        std::fs::read_to_string(project.join("codecs/minors.src")).expect("the file is written");

    assert!(
        text.starts_with("// Generated by typeport from minors 1.1; do not edit.\n"),
        "{text}"
    );
    assert!(text.contains("\nexport MINOR = 1\n"), "{text}");
    assert!(text.contains("\nexport encode_ring = function("), "{text}");
}

#[test]
fn should_name_the_languages_for_an_unknown_language_of_typeport_toml() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/unknown");

    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).expect("the project folder is created");
    std::fs::write(
        project.join("typeport.toml"),
        "[[target]]\nlanguage = \"go\"\nfolders = []\noutput = \".\"\n",
    )
    .expect("the configuration is written");

    let output = Typeport::run_in(&project, &["generate"]);
    let languages: &[&str] = &[
        #[cfg(feature = "ts")]
        "`ts`",
        #[cfg(feature = "cs")]
        "`cs`",
        #[cfg(feature = "rs")]
        "`rs`",
        #[cfg(feature = "greyscript")]
        "`greyscript`",
    ];
    let expected = format!(
        "unknown language `go`; the languages are {}",
        languages.join(", ")
    );

    assert!(!output.status.success());
    assert_eq!(
        Typeport::read_errors(&output).trim_end(),
        expected.trim_end()
    );
}
