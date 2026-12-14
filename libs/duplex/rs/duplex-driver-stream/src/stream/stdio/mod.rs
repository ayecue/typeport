#[cfg(unix)]
mod unix;
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "SetStdHandle, which points the standard output handle at standard error, has no safe binding"
)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::{SavedFlags, Stdio};
#[cfg(windows)]
pub(crate) use windows::Stdio;
