#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotStats {
    pub pending_bytes: usize,
    pub pending_keys: usize,
    pub replaced: u64,
    pub expired: u64,
    pub invalidated: u64,
    pub committed: u64,
}
