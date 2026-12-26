use crate::definition::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::output::batch) struct OutboxKey {
    pub(in crate::output::batch) role: Role,
    pub(in crate::output::batch) channel: u32,
}
