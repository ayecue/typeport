use crate::keys::EntryId;

pub(crate) enum Arrival {
    New(EntryId),
    Duplicate,
    Full,
}
