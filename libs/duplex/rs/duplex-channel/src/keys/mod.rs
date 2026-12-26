mod slots;
pub(crate) mod work;

pub(crate) use duplex_transport::endpoint::{WorkToken, WriteWaiterKey};
pub(crate) use slots::{EntryId, HookKey, NotificationId};
