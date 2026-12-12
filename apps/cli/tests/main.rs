use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[test]
fn should_check_schema_and_protocol_folders_alike() {
    let output = run_typeport(&[
        "check",
        &fixture("libs/typedef/fixtures/gauge").display().to_string(),
        &fixture("libs/duplex/fixtures/vault").display().to_string(),
    ]);

    assert!(output.status.success(), "{}", read_errors(&output));
}

#[test]
fn should_name_the_commit_command_for_an_edited_model() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/ruler");

    let _ = std::fs::remove_dir_all(&folder);

    copy_folder(&fixture("libs/typedef/fixtures/ruler"), &folder);

    let model = folder.join("model.schema");
    let source = std::fs::read_to_string(&model).expect("the model");

    std::fs::write(&model, format!("{source}\nstruct Added {{}}\n")).expect("the edit");

    let output = run_typeport(&["check", &folder.display().to_string()]);

    assert!(!output.status.success());
    assert!(
        read_errors(&output).contains(&format!("run `typeport commit {}`", folder.display())),
        "{}",
        read_errors(&output)
    );
}

#[test]
fn should_generate_the_targets_of_typeport_toml_and_check_them() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/project");

    let _ = std::fs::remove_dir_all(&project);

    std::fs::create_dir_all(&project).expect("the project folder is created");
    std::fs::write(
        project.join("typeport.toml"),
        format!(
            "[[target]]\nlanguage = \"ts\"\nfolders = [{gauge:?}, {ruler:?}]\noutput = \"generated\"\ncodecs = [\"json\"]\n",
            gauge = fixture("libs/typedef/fixtures/gauge"),
            ruler = fixture("libs/typedef/fixtures/ruler"),
        ),
    )
    .expect("the configuration is written");

    let generate = run_typeport_in(&project, &["generate"]);
    let file = project.join("generated/gauge.ts");

    assert!(generate.status.success(), "{}", read_errors(&generate));
    assert!(
        std::fs::read_to_string(&file)
            .expect("the module is written")
            .contains("from \"./ruler.js\"")
    );
    assert!(
        run_typeport_in(&project, &["generate", "--check"])
            .status
            .success()
    );

    std::fs::write(&file, "stale").expect("the edit");

    let check = run_typeport_in(&project, &["generate", "--check"]);

    assert!(!check.status.success());
    assert!(
        read_errors(&check).contains("run `typeport generate` to update 1 file(s)"),
        "{}",
        read_errors(&check)
    );
}

#[test]
fn should_set_language_options_from_flags() {
    let output_folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/options");

    let _ = std::fs::remove_dir_all(&output_folder);

    let output = run_typeport(&[
        "generate",
        "cs",
        &fixture("libs/typedef/fixtures/gauge").display().to_string(),
        "--codec",
        "binary",
        "--option",
        "namespace=App.{Name}",
        "--out",
        &output_folder.display().to_string(),
    ]);
    let text =
        std::fs::read_to_string(output_folder.join("Gauge.g.cs")).expect("the file is written");

    assert!(output.status.success(), "{}", read_errors(&output));
    assert!(text.contains("namespace App.Gauge;"), "{text}");
    assert!(text.contains("using App.Ruler;"), "{text}");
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

    let output = run_typeport_in(&project, &["generate"]);

    assert!(!output.status.success());
    assert_eq!(
        read_errors(&output).trim(),
        "unknown language `go`; the languages are `ts`, `cs`, `rs`"
    );
}

fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn run_typeport(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_typeport"))
        .args(arguments)
        .output()
        .expect("typeport runs")
}

fn run_typeport_in(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_typeport"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .expect("typeport runs")
}

fn read_errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the folder is created");

    for entry in std::fs::read_dir(from).expect("the folder").flatten() {
        let target = to.join(entry.file_name());

        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("the file is copied");
        }
    }
}
