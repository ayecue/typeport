use std::process::{Command, Output};

pub struct Summary;

impl Summary {
    pub fn run(arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_typeport-summary"))
            .args(arguments)
            .output()
            .expect("typeport-summary runs")
    }

    pub fn read_errors(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}
