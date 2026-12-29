/// Chosen by the role, since the checks depend on which peer sent the data. Framing and
/// `max_message` limits always apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationSettings {
    /// Checks received values and enforces the declared size and item limits.
    pub input: bool,
    /// Checks sent values.
    pub output: bool,
    /// Enforces the declared size limits on sent messages.
    pub output_limit: bool,
}
