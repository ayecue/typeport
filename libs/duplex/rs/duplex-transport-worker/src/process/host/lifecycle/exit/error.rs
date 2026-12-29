use std::fmt::{self, Debug, Display};
use std::io;

use duplex_transport::Error;

use super::Exit;

#[derive(Debug)]
pub enum ProcessError<F: Debug> {
    Exit {
        error: Error<F>,
        exit: Exit,
        stderr_tail: String,
    },
    Unhealthy(Error<F>),
    Call(Error<F>),
    Wait {
        error: Error<F>,
        wait: io::Error,
    },
}

impl<F: Debug> ProcessError<F> {
    pub fn transport_error(&self) -> &Error<F> {
        match self {
            Self::Exit { error, .. }
            | Self::Wait { error, .. }
            | Self::Unhealthy(error)
            | Self::Call(error) => error,
        }
    }
}

impl<F: Debug> Display for ProcessError<F> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exit {
                error,
                exit,
                stderr_tail,
            } => {
                write!(formatter, "{error}: the worker ended: {exit}")?;
                if !stderr_tail.trim().is_empty() {
                    write!(formatter, "; its error output: {}", stderr_tail.trim_end())?;
                }

                Ok(())
            }
            Self::Unhealthy(error) => write!(
                formatter,
                "{error}: the worker runs but stopped responding to health checks"
            ),
            Self::Call(error) => Display::fmt(error, formatter),
            Self::Wait { error, wait } => {
                write!(
                    formatter,
                    "{error}: the worker's exit can't be read: {wait}"
                )
            }
        }
    }
}

impl<F: Debug> std::error::Error for ProcessError<F> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Wait { wait, .. } => Some(wait),
            _ => None,
        }
    }
}
