#[cfg(unix)]
mod unix;
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Win32 has no safe bindings for creating, joining, or terminating the worker's job object"
)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::ProcessTree;
#[cfg(windows)]
pub(crate) use windows::ProcessTree;
