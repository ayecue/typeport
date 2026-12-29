use std::process::Stdio;

/// Line endings are excluded, and calls run on the `LocalSet` thread.
pub type StderrLineCallback = Box<dyn FnMut(&str) + Send>;

pub enum StderrMode {
    Capture {
        tail: usize,
        lines: Option<StderrLineCallback>,
    },
    Inherit,
    Null,
}

impl StderrMode {
    pub const DEFAULT_TAIL: usize = 4096;

    pub fn capture_tail(bytes: usize) -> Self {
        Self::Capture {
            tail: bytes,
            lines: None,
        }
    }

    /// Also captures `DEFAULT_TAIL` bytes.
    pub fn capture_lines(callback: impl FnMut(&str) + Send + 'static) -> Self {
        Self::Capture {
            tail: Self::DEFAULT_TAIL,
            lines: Some(Box::new(callback)),
        }
    }

    pub(in crate::process::host) fn to_stdio(&self) -> Stdio {
        match self {
            Self::Capture { .. } => Stdio::piped(),
            Self::Inherit => Stdio::inherit(),
            Self::Null => Stdio::null(),
        }
    }
}

impl Default for StderrMode {
    fn default() -> Self {
        Self::capture_tail(Self::DEFAULT_TAIL)
    }
}
