use super::ReceiveOutcome;

pub(crate) trait SecuritySession {
    fn is_ready(&self) -> bool;
    fn seal(&mut self, bytes: &mut Vec<u8>, start: usize) -> Option<()>;
    fn receive(&mut self, envelope: &[u8]) -> ReceiveOutcome;
}
