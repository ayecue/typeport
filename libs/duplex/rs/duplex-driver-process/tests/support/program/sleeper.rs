use std::process::{Command, Stdio};

/// Its new parent reaps it after the test.
pub struct Sleeper;

impl Sleeper {
    pub fn start() -> u32 {
        Self::create_command()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the sleeper starts")
            .id()
    }

    #[cfg(unix)]
    fn create_command() -> Command {
        let mut command = Command::new("sleep");

        command.arg("30");

        command
    }

    #[cfg(windows)]
    fn create_command() -> Command {
        let mut command = Command::new("ping");

        command.args(["-n", "30", "127.0.0.1"]);

        command
    }
}
