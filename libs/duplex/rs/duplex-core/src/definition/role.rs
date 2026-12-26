use super::Role;

impl Role {
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Client => Self::Provider,
            Self::Provider => Self::Client,
        }
    }
}
