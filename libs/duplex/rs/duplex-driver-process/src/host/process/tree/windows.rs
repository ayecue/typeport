use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use tokio::process::{Child, Command};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};

/// Processes that start before `join` completes are not part of the job.
pub(crate) struct ProcessTree {
    job: OwnedHandle,
}

impl ProcessTree {
    pub(crate) fn prepare(_command: &mut Command) {}

    pub(crate) fn join(child: &Child) -> io::Result<Self> {
        let process = child
            .raw_handle()
            .ok_or_else(|| io::Error::other("the worker has no process handle for its job"))?;
        // SAFETY: null security attributes and a null name are valid arguments; they create an unnamed job with the
        // default security descriptor.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };

        if job.is_null() {
            return Err(Self::describe_error("created"));
        }

        // SAFETY: `job` is the open handle `CreateJobObjectW` just returned, which nothing else owns or closes.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };

        // SAFETY: `job` is open while `self` owns it, and `process` is the open handle of the live `child`.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
            return Err(Self::describe_error("joined"));
        }

        Ok(Self { job })
    }

    pub(crate) fn kill(&self) -> io::Result<()> {
        // SAFETY: `self.job` is an open job handle that `self` owns.
        if unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) } == 0 {
            return Err(Self::describe_error("ended"));
        }

        Ok(())
    }

    fn describe_error(action: &str) -> io::Error {
        let error = io::Error::last_os_error();

        io::Error::new(
            error.kind(),
            format!("the worker's job can't be {action}: {error}"),
        )
    }
}
