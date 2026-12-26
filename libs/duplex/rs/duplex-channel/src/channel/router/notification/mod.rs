mod handler;
mod next;

pub(in crate::channel) use handler::{NotificationCallback, NotificationHandler};
pub use next::NextNotification;
