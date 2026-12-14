use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncRead;

use super::Process;
use super::plain::PlainProcess;
use super::thread::ProcessThread;
use super::tree::ProcessTree;
use crate::host::stderr::StderrMode;

pub struct Command {
    program: OsString,
    args: Vec<OsString>,
    current_dir: Option<PathBuf>,
    environment: Environment,
    stderr: StderrMode,
    is_tree_kill: bool,
    is_window_hidden: bool,
    exit_wait: Duration,
}

impl Command {
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        Self {
            program: program.as_ref().to_owned(),
            args: Vec::new(),
            current_dir: None,
            environment: Environment::default(),
            stderr: StderrMode::default(),
            is_tree_kill: false,
            is_window_hidden: false,
            exit_wait: Process::EXIT_WAIT,
        }
    }

    #[must_use]
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());

        self
    }

    #[must_use]
    pub fn args(mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));

        self
    }

    #[must_use]
    pub fn current_dir(mut self, folder: impl Into<PathBuf>) -> Self {
        self.current_dir = Some(folder.into());

        self
    }

    /// Windows also inherits `SystemRoot`, which many programs require to start.
    #[must_use]
    pub fn env_clear(mut self) -> Self {
        self.environment.clear();

        self
    }

    #[must_use]
    pub fn env_allow(mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.environment.allow(names);

        self
    }

    #[must_use]
    pub fn env_remove(mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.environment.remove(names);

        self
    }

    #[must_use]
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.environment.set(name, value);

        self
    }

    /// Defaults to a tail of `StderrMode::DEFAULT_TAIL` bytes.
    #[must_use]
    pub fn stderr(mut self, mode: StderrMode) -> Self {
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
    /// `Process::EXIT_WAIT`.
    #[must_use]
    pub fn exit_wait(mut self, exit_wait: Duration) -> Self {
        self.exit_wait = exit_wait;

        self
    }

    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn spawn(self) -> io::Result<Process> {
        let (mut child, tree) = self.start(Stdio::piped())?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other(
                "the worker's standard streams aren't piped",
            ));
        };
        let stderr = Self::take_stderr(&mut child);

        Ok(Process::start(
            Box::new(child),
            stdout,
            stdin,
            stderr,
            self.stderr,
            tree,
            self.exit_wait,
        ))
    }

    /// Starts a plain process: `lines` receives its standard output lines without line endings on the `LocalSet`
    /// thread; standard input is null.
    ///
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn spawn_plain(self, lines: impl FnMut(&str) + 'static) -> io::Result<PlainProcess> {
        let (mut child, tree) = self.start(Stdio::null())?;
        let Some(stdout) = child.stdout.take() else {
            return Err(io::Error::other(
                "the plain process's standard output isn't piped",
            ));
        };
        let stderr = Self::take_stderr(&mut child);

        Ok(PlainProcess::start(
            Box::new(child),
            stdout,
            lines,
            stderr,
            self.stderr,
            tree,
            self.exit_wait,
        ))
    }

    /// `setup` and the transport run on the new thread's current-thread runtime and `LocalSet`.
    pub fn spawn_on_thread<S: 'static>(
        self,
        name: &str,
        setup: impl FnOnce(&Process) -> S + Send + 'static,
    ) -> io::Result<ProcessThread<S>> {
        ProcessThread::start(name, move || {
            let process = self.spawn()?;
            let state = setup(&process);

            Ok((process, state))
        })
    }

    fn start(&self, stdin: Stdio) -> io::Result<(tokio::process::Child, Option<ProcessTree>)> {
        let mut command = tokio::process::Command::new(&self.program);

        command
            .args(&self.args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(self.stderr.to_stdio())
            .kill_on_drop(true);
        if let Some(folder) = &self.current_dir {
            command.current_dir(folder);
        }

        self.environment.apply(&mut command);
        if self.is_tree_kill {
            ProcessTree::prepare(&mut command);
        }

        #[cfg(windows)]
        if self.is_window_hidden {
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }

        let child = command.spawn().map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "the program {} can't start: {error}",
                    self.program.to_string_lossy()
                ),
            )
        })?;
        let tree = if self.is_tree_kill {
            Some(ProcessTree::join(&child)?)
        } else {
            None
        };

        Ok((child, tree))
    }

    fn take_stderr(child: &mut tokio::process::Child) -> Option<Box<dyn AsyncRead + Unpin>> {
        child
            .stderr
            .take()
            .map(|stderr| Box::new(stderr) as Box<dyn AsyncRead + Unpin>)
    }
}

#[derive(Default)]
pub(super) struct Environment {
    is_clear: bool,
    allow_names: Vec<OsString>,
    remove_names: Vec<OsString>,
    variables: Vec<(OsString, OsString)>,
}

impl Environment {
    #[cfg(windows)]
    const INHERIT_NAMES: &[&str] = &["SystemRoot"];
    #[cfg(not(windows))]
    const INHERIT_NAMES: &[&str] = &[];

    pub(super) fn clear(&mut self) {
        self.is_clear = true;
    }

    pub(super) fn allow(&mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) {
        self.is_clear = true;
        self.allow_names
            .extend(names.into_iter().map(|name| name.as_ref().to_owned()));
    }

    pub(super) fn remove(&mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) {
        self.remove_names
            .extend(names.into_iter().map(|name| name.as_ref().to_owned()));
    }

    pub(super) fn set(&mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) {
        self.variables
            .push((name.as_ref().to_owned(), value.as_ref().to_owned()));
    }

    pub(super) fn apply(&self, command: &mut tokio::process::Command) {
        if self.is_clear {
            command.env_clear();
            for name in Self::INHERIT_NAMES
                .iter()
                .map(OsStr::new)
                .chain(self.allow_names.iter().map(OsString::as_os_str))
            {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
        }

        for name in &self.remove_names {
            command.env_remove(name);
        }

        for (name, value) in &self.variables {
            command.env(name, value);
        }
    }
}
