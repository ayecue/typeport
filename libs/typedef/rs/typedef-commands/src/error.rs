use std::fmt::{self, Display, Formatter};

use typedef_schema::{HistoryError, HistoryFileError};

#[derive(Debug)]
pub struct CommandError {
    message: String,
}

impl CommandError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl Display for CommandError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<HistoryError> for CommandError {
    fn from(error: HistoryError) -> Self {
        Self::new(error.to_string())
    }
}

impl From<HistoryFileError> for CommandError {
    fn from(error: HistoryFileError) -> Self {
        Self::new(error.to_string())
    }
}
