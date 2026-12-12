use std::fmt::{self, Display, Formatter};

use typecast_core::{CodecError, CodecFailure};

use crate::definition::ErrorCode;

impl ErrorCode {
    #[doc(hidden)]
    #[must_use]
    pub fn from_migration_error(error: impl CodecError) -> Self {
        match error.into_failure() {
            CodecFailure::Unavailable => Self::UnsupportedVersion,
            _ => Self::MalformedMessage,
        }
    }

    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::ClosedChannel => "the channel closed",
            Self::Timeout => "the connection timed out",
            Self::VersionMismatch => {
                "the protocol versions of the client and the provider are incompatible"
            }
            Self::Busy => "the channel is already connected",
            Self::ConnectionLoss => "the connection to the other peer was lost",
            Self::Panic => "a peer failed",
            Self::UnhandledMessage => "no handler took the message",
            Self::DroppedMessage => "the message got no response",
            Self::HandlerFailure => "the handler of the message failed",
            Self::MalformedMessage => "a message couldn't be written or read",
            Self::UnsupportedVersion => "the version isn't supported",
            Self::Denial => "the provider denied the client",
            Self::Cancellation => "the sender cancelled the message",
            Self::Insecure => "the transport isn't secure enough",
            Self::Overload => "a peer reached its limits",
            Self::Invalid => "a value doesn't meet what its definition requires",
        }
    }
}

impl Display for ErrorCode {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl From<typedef_core::MigrationError> for ErrorCode {
    fn from(_: typedef_core::MigrationError) -> Self {
        Self::UnsupportedVersion
    }
}
