use std::panic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicPolicy {
    /// Prevents the host from waiting indefinitely for a response.
    Exit(u8),
    /// A transport-thread panic rejects its call with `DroppedMessage`; a `HandlerThread` panic fails its call with
    /// the failure type's `TryFrom<HandlerError>`.
    Continue,
}

impl PanicPolicy {
    pub const EXIT_CODE: u8 = 101;

    /// The panic hook is process-wide; `Exit` also terminates a test process running a worker on one of its threads.
    pub(super) fn install(self) {
        let Self::Exit(code) = self else {
            return;
        };
        let previous = panic::take_hook();

        panic::set_hook(Box::new(move |info| {
            previous(info);
            std::process::exit(i32::from(code));
        }));
    }
}

impl Default for PanicPolicy {
    fn default() -> Self {
        Self::Exit(Self::EXIT_CODE)
    }
}
