use std::fs::File;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::FileTypeExt;

use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::UnixStream;
use tokio::net::unix::pipe;

pub(crate) struct Stdio {
    pub(crate) reader: Box<dyn AsyncRead + Unpin>,
    pub(crate) writer: Box<dyn AsyncWrite + Unpin>,
    pub(crate) saved_flags: Option<SavedFlags>,
}

pub(crate) struct SavedFlags(Vec<(OwnedFd, OFlags)>);

enum Kind {
    Pipe,
    Socket,
    Other,
}

impl Stdio {
    pub(crate) fn open() -> Self {
        let mut saved_flags = SavedFlags(Vec::new());
        let reader = Self::open_reader(&mut saved_flags);
        let writer = Self::open_writer(io::stdout().as_fd(), &mut saved_flags)
            .unwrap_or_else(|| Box::new(tokio::io::stdout()));

        Self::new(reader, writer, saved_flags)
    }

    pub(crate) fn reserve() -> io::Result<Self> {
        let output = io::stdout().as_fd().try_clone_to_owned()?;

        rustix::stdio::dup2_stdout(io::stderr())?;

        let mut saved_flags = SavedFlags(Vec::new());
        let reader = Self::open_reader(&mut saved_flags);
        let writer = Self::open_writer(output.as_fd(), &mut saved_flags)
            .unwrap_or_else(|| Box::new(tokio::fs::File::from_std(File::from(output))));

        Ok(Self::new(reader, writer, saved_flags))
    }

    fn new(
        reader: Box<dyn AsyncRead + Unpin>,
        writer: Box<dyn AsyncWrite + Unpin>,
        saved_flags: SavedFlags,
    ) -> Self {
        Self {
            reader,
            writer,
            saved_flags: (!saved_flags.0.is_empty()).then_some(saved_flags),
        }
    }

    fn open_reader(saved_flags: &mut SavedFlags) -> Box<dyn AsyncRead + Unpin> {
        match Self::take_reactor_fd(io::stdin().as_fd(), saved_flags) {
            Some((fd, Kind::Pipe)) => pipe::Receiver::from_owned_fd(fd)
                .map(|reader| Box::new(reader) as Box<dyn AsyncRead + Unpin>)
                .ok(),
            Some((fd, Kind::Socket)) => Self::from_socket(fd)
                .map(|reader| Box::new(reader) as Box<dyn AsyncRead + Unpin>)
                .ok(),
            _ => None,
        }
        .unwrap_or_else(|| Box::new(tokio::io::stdin()))
    }

    /// `None` when `fd` is neither a pipe nor a socket, which the reactor can't wait on.
    fn open_writer(
        fd: BorrowedFd<'_>,
        saved_flags: &mut SavedFlags,
    ) -> Option<Box<dyn AsyncWrite + Unpin>> {
        match Self::take_reactor_fd(fd, saved_flags) {
            Some((fd, Kind::Pipe)) => pipe::Sender::from_owned_fd(fd)
                .map(|writer| Box::new(writer) as Box<dyn AsyncWrite + Unpin>)
                .ok(),
            Some((fd, Kind::Socket)) => Self::from_socket(fd)
                .map(|writer| Box::new(writer) as Box<dyn AsyncWrite + Unpin>)
                .ok(),
            _ => None,
        }
    }

    fn take_reactor_fd(
        fd: BorrowedFd<'_>,
        saved_flags: &mut SavedFlags,
    ) -> Option<(OwnedFd, Kind)> {
        let file = File::from(fd.try_clone_to_owned().ok()?);
        let file_type = file.metadata().ok()?.file_type();
        let kind = if file_type.is_fifo() {
            Kind::Pipe
        } else if file_type.is_socket() {
            Kind::Socket
        } else {
            Kind::Other
        };

        if matches!(kind, Kind::Other) {
            return None;
        }

        let flags = fcntl_getfl(&file).ok()?;

        saved_flags.0.push((fd.try_clone_to_owned().ok()?, flags));

        Some((OwnedFd::from(file), kind))
    }

    fn from_socket(fd: OwnedFd) -> io::Result<UnixStream> {
        let socket = std::os::unix::net::UnixStream::from(fd);

        socket.set_nonblocking(true)?;

        UnixStream::from_std(socket)
    }
}

impl Drop for SavedFlags {
    fn drop(&mut self) {
        for (fd, flags) in &self.0 {
            let _ = fcntl_setfl(fd, *flags);
        }
    }
}

#[cfg(test)]
#[path = "tests/unix.rs"]
mod tests;
