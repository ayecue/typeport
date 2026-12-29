#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub queued_items: usize,
    pub pending_items: usize,
    pub active_responses: usize,
    pub incoming_items: usize,
}

impl Limits {
    pub const DEFAULT: Self = Self {
        queued_items: 2048,
        pending_items: 16_384,
        active_responses: 8192,
        incoming_items: 16_384,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}
