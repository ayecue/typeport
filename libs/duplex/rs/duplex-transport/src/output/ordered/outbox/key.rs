use crate::definition::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::output::ordered) struct OutboxKey {
    pub(in crate::output::ordered) role: Role,
    pub(in crate::output::ordered) channel: u32,
}
