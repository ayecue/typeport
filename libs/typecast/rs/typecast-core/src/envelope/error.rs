#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StreamError {
    #[error("a record of {length} bytes is longer than {maximum}")]
    RecordSize { length: usize, maximum: usize },
    #[error("a record header exceeds {maximum} bytes")]
    HeaderSize { maximum: usize },
    #[error("the input ends inside a record")]
    Incomplete,
}
