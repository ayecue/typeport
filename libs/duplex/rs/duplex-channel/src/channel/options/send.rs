use duplex_transport::Bundle;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SendOptions {
    pub bundle: Option<Bundle>,
}
