use std::io;
use std::process::Stdio;

use duplex_transport::{DriverCapabilities, Transport};
use duplex_transport_stream::{StreamDriver, StreamFamily};
use tokio::io::AsyncRead;

use super::Command;
use crate::process::host::lifecycle::{ProcessTree, Supervisor};
use crate::process::host::{PreparedProcess, ProcessThread};

impl Command {
    /// The child is owned immediately; its transport remains inert through registration.
    pub fn prepare<R: DriverCapabilities<TransportKind = StreamFamily>>(
        self,
        roles: R,
    ) -> io::Result<PreparedProcess<StreamDriver<R>>> {
        let (mut child, tree) = self.start()?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other(
                "the worker's standard streams aren't piped",
            ));
        };
        let stderr = Self::take_stderr(&mut child);

        Ok(PreparedProcess::prepare(
            roles,
            Supervisor::new(Box::new(child), tree),
            stdout,
            stdin,
            stderr,
            self.stderr,
            self.exit_wait,
            self.transport_options,
        ))
    }

    /// `setup` and the transport run on the new thread's current-thread runtime and `LocalSet`.
    pub fn spawn_on_thread<
        R: DriverCapabilities<TransportKind = StreamFamily> + Send,
        S: 'static,
    >(
        self,
        name: &str,
        roles: R,
        setup: impl FnOnce(&Transport<StreamDriver<R>>) -> io::Result<S> + Send + 'static,
    ) -> io::Result<ProcessThread<StreamDriver<R>, S>> {
        ProcessThread::start(name, move || {
            let owner = self.prepare(roles)?;
            let state = setup(owner.transport())?;

            Ok((owner, state))
        })
    }

    fn start(&self) -> io::Result<(tokio::process::Child, Option<ProcessTree>)> {
        let mut command = tokio::process::Command::new(&self.program);

        command
            .args(&self.args)
            .stdin(Stdio::piped())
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
