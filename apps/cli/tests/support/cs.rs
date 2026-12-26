use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub struct CsProject(PathBuf);

impl CsProject {
    pub fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();

        Self(folder)
    }

    pub fn add_schema(&self, name: &str, source: &str) {
        self.add_model(name, "schema", source);
    }

    pub fn add_protocol(&self, name: &str, imports: &str, field: &str, declarations: &str) {
        let source = format!(
            r#"use core 1.0;
{imports}
protocol Service = "service" {{
    provider Server {{ message Submit {{ {field} }} }}
    client User {{}}
}}
{declarations}
"#
        );

        self.add_model(name, "protocol", &source);
    }

    fn add_model(&self, name: &str, extension: &str, source: &str) {
        let folder = self.0.join(name);

        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("model.{extension}")), source).unwrap();
        self.run(&["commit", "--confirmed", name]);
    }

    pub fn run(&self, args: &[&str]) {
        let output = self.execute(args);

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    pub fn assert_rejection(&self, name: &str, reason: &str) {
        let output = self.execute(&[
            "generate", "cs", name, "--role", "client", "--out", "rejected",
        ]);
        let error = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(error.contains(reason), "{error}");
        assert!(!self.0.join("rejected").exists());
    }

    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn execute(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_typeport"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
}
