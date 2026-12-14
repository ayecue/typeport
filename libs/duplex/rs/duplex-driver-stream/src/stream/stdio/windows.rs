use std::fs::File;
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle};

use tokio::io::{AsyncRead, AsyncWrite};
use windows_sys::Win32::System::Console::{STD_OUTPUT_HANDLE, SetStdHandle};

pub(crate) struct Stdio {
    pub(crate) reader: Box<dyn AsyncRead + Unpin>,
    pub(crate) writer: Box<dyn AsyncWrite + Unpin>,
}

impl Stdio {
    pub(crate) fn open() -> Self {
        Self {
            reader: Box::new(tokio::io::stdin()),
            writer: Box::new(tokio::io::stdout()),
        }
    }

    pub(crate) fn reserve() -> io::Result<Self> {
        let output = io::stdout().as_handle().try_clone_to_owned()?;
        let stderr = io::stderr();

        // SAFETY: `SetStdHandle` only stores the handle value for later `GetStdHandle` calls. The value is the
        // process's standard error handle, which stays open for the life of the process, so every later lookup gets
        // a valid handle.
        if unsafe { SetStdHandle(STD_OUTPUT_HANDLE, stderr.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(Self {
            reader: Box::new(tokio::io::stdin()),
            writer: Box::new(tokio::fs::File::from_std(File::from(output))),
        })
    }
}
