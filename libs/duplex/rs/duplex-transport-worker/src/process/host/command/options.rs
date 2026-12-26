use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::time::Duration;

use super::environment::Environment;
use crate::process::host::StderrMode;

pub struct Command {
    pub(super) program: OsString,
    pub(super) args: Vec<OsString>,
    pub(super) current_dir: Option<PathBuf>,
    pub(super) environment: Environment,
    pub(super) stderr: StderrMode,
    pub(super) is_tree_kill: bool,
    pub(super) is_window_hidden: bool,
    pub(super) transport_options: duplex_transport::TransportOptions,
    pub(super) exit_wait: Duration,
}

impl Command {
    pub const EXIT_WAIT: Duration = Duration::from_secs(2);

    #[must_use]
    pub fn set_transport_options(mut self, options: duplex_transport::TransportOptions) -> Self {
        self.transport_options = options;

        self
    }

    pub fn new(program: impl AsRef<OsStr>) -> Self {
        Self {
            program: program.as_ref().to_owned(),
            args: Vec::new(),
            current_dir: None,
            environment: Environment::default(),
            stderr: StderrMode::default(),
            is_tree_kill: false,
            is_window_hidden: false,
            transport_options: duplex_transport::TransportOptions::default(),
            exit_wait: Command::EXIT_WAIT,
        }
    }

    #[must_use]
    pub fn add_arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());

        self
    }

    #[must_use]
    pub fn add_args(mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));

        self
    }

    #[must_use]
    pub fn set_current_dir(mut self, folder: impl Into<PathBuf>) -> Self {
        self.current_dir = Some(folder.into());

        self
    }

    /// Windows also inherits `SystemRoot`, which many programs require to start.
    #[must_use]
    pub fn clear_env(mut self) -> Self {
        self.environment.clear();

        self
    }

    #[must_use]
    pub fn allow_env(mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.environment.allow(names);

        self
    }

    #[must_use]
    pub fn remove_env(mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.environment.remove(names);

        self
    }

    #[must_use]
    pub fn set_env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.environment.set(name, value);

        self
    }

    /// Defaults to a tail of `StderrMode::DEFAULT_TAIL` bytes.
    #[must_use]
    pub fn set_stderr(mut self, mode: StderrMode) -> Self {
        self.stderr = mode;

        self
    }

    /// Uses the process group on Unix and the job object on Windows.
    #[must_use]
    pub fn kill_tree(mut self, is_tree_kill: bool) -> Self {
        self.is_tree_kill = is_tree_kill;

        self
    }

    /// On Windows, the program and the console programs it starts run without a console window
    /// (`CREATE_NO_WINDOW`). Other systems open no window for a child.
    #[must_use]
    pub fn hide_window(mut self, is_window_hidden: bool) -> Self {
        self.is_window_hidden = is_window_hidden;

        self
    }

    /// Used by `Process::explain` after disconnection and by `kill` and `stop` after a kill. Defaults to
    /// `Command::EXIT_WAIT`.
    #[must_use]
    pub fn set_exit_wait(mut self, exit_wait: Duration) -> Self {
        self.exit_wait = exit_wait;

        self
    }
}
