#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayError {
    Disconnected(duplex_core::ErrorCode),
    UntrackedDriver,
    UnsupportedRole,
    MissingCapabilities,
    Insecure,
    DuplicateEndpoint,
}
