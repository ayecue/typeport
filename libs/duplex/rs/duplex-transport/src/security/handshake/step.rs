use super::HandshakeOutcome;

pub(in crate::security) enum Step {
    Send(Vec<u8>),
    Complete(Option<Vec<u8>>, Box<HandshakeOutcome>),
}
