#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::security) enum HandshakeRefusal {
    Invalid,
    UnknownIdentity,
}
