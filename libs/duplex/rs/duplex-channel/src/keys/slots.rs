use super::WriteWaiterKey;

slotmap::new_key_type! {
    pub(crate) struct EntryId;
    pub(crate) struct NotificationId;
    pub(crate) struct HookKey;
}

const _: () = assert!(size_of::<Option<EntryId>>() == size_of::<EntryId>());
const _: () = assert!(size_of::<Option<WriteWaiterKey>>() == size_of::<EntryId>());
