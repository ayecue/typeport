use duplex_transport_worker::process::PanicPolicy;

#[derive(Clone, Copy)]
pub struct Settings {
    pub panic_policy: PanicPolicy,
    pub is_stdout_for_transport: bool,
    pub is_window_report_active: bool,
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
            is_window_report_active: variable("WORK_WINDOW").as_deref() == Some("report"),
        }
    }
}
