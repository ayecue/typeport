use crate::definition::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Capabilities(u8);

impl Capabilities {
    pub const CLIENT: Self = Self(0b001);
    pub const DUPLEX: Self = Self::CLIENT.with(Self::PROVIDER).with(Self::PERSISTENT);
    pub const NONE: Self = Self(0);
    pub const PERSISTENT: Self = Self(0b100);
    pub const PROVIDER: Self = Self(0b010);

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn supports(self, role: Role, requires: Self) -> bool {
        let hosts = match role {
            Role::Client => Self::CLIENT,
            Role::Provider => Self::PROVIDER,
        };

        self.contains(hosts.with(requires))
    }
}
