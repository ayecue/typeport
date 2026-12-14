use duplex_driver_process::PanicPolicy;

/// `WORK_PANIC=continue` and `WORK_STDOUT=shared` configure the test worker.
#[derive(Clone, Copy)]
pub struct Settings {
    pub panic_policy: PanicPolicy,
    pub is_stdout_for_transport: bool,
}

impl Settings {
    pub fn read() -> Self {
        let variable = |name| std::env::var(name).ok();

        Self {
            panic_policy: match variable("WORK_PANIC").as_deref() {
                Some("continue") => PanicPolicy::Continue,
                _ => PanicPolicy::default(),
            },
            is_stdout_for_transport: variable("WORK_STDOUT").as_deref() != Some("shared"),
        }
    }
}
