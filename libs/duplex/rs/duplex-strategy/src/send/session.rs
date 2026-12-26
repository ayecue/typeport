/// Generation is local to the endpoint. Peers can reuse connection IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SendSession {
    pub connection: u32,
    pub generation: u64,
    pub major: u16,
    pub minor: u16,
    pub native: bool,
}
