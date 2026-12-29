use std::path::Path;
use std::process::{Command, Output};

pub struct Typeport;

impl Typeport {
    pub fn run(arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_typeport"))
            .args(arguments)
            .output()
            .expect("typeport runs")
    }

    pub fn run_in(folder: &Path, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_typeport"))
            .args(arguments)
            .current_dir(folder)
            .output()
            .expect("typeport runs")
    }

    pub fn read_errors(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}
