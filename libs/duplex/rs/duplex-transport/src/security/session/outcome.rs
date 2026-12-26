pub(crate) enum ReceiveOutcome {
    Batch(Vec<u8>),
    Reply(Vec<u8>),
    NoOutput,
    Failure,
}
