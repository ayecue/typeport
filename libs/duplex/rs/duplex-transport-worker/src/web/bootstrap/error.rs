use duplex_transport::StartError;

/// The host transferred ports that don't match its channel list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidBootstrap {
    #[error("received {ports} channel ports for {channels} channel IDs")]
    PortCount { channels: usize, ports: usize },
    #[error("channel {0} has more than one port")]
    DuplicateChannel(u32),
    #[error("the bootstrap contains the same port more than once")]
    DuplicatePort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ClaimError {
    #[error("the main port is already claimed")]
    MainPortClaimed,
    #[error("channel {0} has no unclaimed port")]
    MissingChannel(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BootstrapError<E> {
    #[error(transparent)]
    Invalid(InvalidBootstrap),
    #[error("worker setup failed: {0}")]
    Setup(E),
    #[error("worker setup did not claim the main port")]
    UnclaimedMain,
    #[error("worker setup did not claim the port of channel {0}")]
    UnclaimedChannel(u32),
    #[error(transparent)]
    Start(StartError),
}
