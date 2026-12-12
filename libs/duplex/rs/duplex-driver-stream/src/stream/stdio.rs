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
        let reader = match Self::take_reactor_fd(io::stdin().as_fd(), &mut saved_flags) {
            Some((fd, Kind::Pipe)) => pipe::Receiver::from_owned_fd(fd)
                .map(|reader| Box::new(reader) as Box<dyn AsyncRead + Unpin>)
                .ok(),
            Some((fd, Kind::Socket)) => Self::from_socket(fd)
                .map(|reader| Box::new(reader) as Box<dyn AsyncRead + Unpin>)
                .ok(),
            _ => None,
        }
        .unwrap_or_else(|| Box::new(tokio::io::stdin()));
        let writer = match Self::take_reactor_fd(io::stdout().as_fd(), &mut saved_flags) {
            Some((fd, Kind::Pipe)) => pipe::Sender::from_owned_fd(fd)
                .map(|writer| Box::new(writer) as Box<dyn AsyncWrite + Unpin>)
                .ok(),
            Some((fd, Kind::Socket)) => Self::from_socket(fd)
                .map(|writer| Box::new(writer) as Box<dyn AsyncWrite + Unpin>)
                .ok(),
            _ => None,
        }
        .unwrap_or_else(|| Box::new(tokio::io::stdout()));

        Self {
            reader,
            writer,
            saved_flags: (!saved_flags.0.is_empty()).then_some(saved_flags),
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
