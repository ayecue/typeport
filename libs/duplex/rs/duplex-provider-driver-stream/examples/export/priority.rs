pub(super) struct Priority;

impl Priority {
    pub fn lower() {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", windows))]
        let _ = thread_priority::ThreadPriority::Min.set_for_current();
    }
}
