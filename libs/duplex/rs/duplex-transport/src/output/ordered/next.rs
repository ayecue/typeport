pub(in crate::output) enum NextBatch {
    Ready { start: usize },
    WaitForCapacity,
    Failure,
    Complete,
}
