use std::fmt;

pub enum ConsoleWindow {
    Absent,
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "only Windows opens console windows")
    )]
    Present,
}

impl ConsoleWindow {
    #[cfg(windows)]
    #[expect(
        unsafe_code,
        reason = "Win32 has no safe binding for reading the console window"
    )]
    pub fn detect() -> Self {
        // SAFETY: `GetConsoleWindow` takes no arguments and only reads the calling process's console.
        let window = unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() };

        if window.is_null() {
            Self::Absent
        } else {
            Self::Present
        }
    }

    /// Other systems open no console window for a child.
    #[cfg(not(windows))]
    pub fn detect() -> Self {
        Self::Absent
    }
}

impl fmt::Display for ConsoleWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Absent => "absent",
            Self::Present => "present",
        })
    }
}
