use super::NotificationMessage;

pub trait SnapshotMessage: NotificationMessage {
    fn snapshot_key(&self) -> u32;
}
