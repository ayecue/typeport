pub mod cli;

use std::ffi::OsStr;
use std::io::IsTerminal;
use std::path::Path;
use std::process::{Command, Stdio};

use typedef_schema::{DefinitionHistory, Schema, SchemaLibrary};

pub struct NonTerminal;

impl NonTerminal {
    pub fn run(test: impl FnOnce()) {
        if !std::io::stdin().is_terminal() {
            test();

            return;
        }

        let current = std::thread::current();
        let name = current.name().expect("the test thread is named");
        let output = Command::new(std::env::current_exe().expect("the test binary"))
            .args(["--exact", name])
            .stdin(Stdio::null())
            .output()
            .expect("run the test without terminal input");
        let stdout = String::from_utf8_lossy(&output.stdout);

        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

pub struct SchemaHistory;

impl SchemaHistory {
    pub fn load(folder: &Path) -> DefinitionHistory<Schema> {
        DefinitionHistory::<Schema>::load(
            folder,
            &mut SchemaLibrary::new([folder.parent().expect("a parent folder").to_path_buf()]),
        )
        .expect("schema history loads")
    }
}

pub struct StdoutCapture;

impl StdoutCapture {
    pub fn run(test_name: &str, vars: &[(&str, &OsStr)]) -> String {
        let mut command = Command::new(std::env::current_exe().expect("the test binary"));

        command
            .args(["--exact", test_name, "--nocapture"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        for (key, value) in vars {
            command.env(key, value);
        }

        let output = command.output().expect("run the child test process");
        let stdout = String::from_utf8_lossy(&output.stdout);

        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "child failed with status {:?}: {stdout}{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );

        stdout.into_owned()
    }
}
