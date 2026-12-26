use super::Binding;
use crate::frame::Route;

pub(in crate::output::delivery) struct StoredFrame {
    pub(in crate::output::delivery) binding: Binding,
    pub(in crate::output::delivery) route: Route,
    pub(in crate::output::delivery) key: u32,
    pub(in crate::output::delivery) bytes: Box<[u8]>,
    pub(in crate::output::delivery) ordered_end: Option<u64>,
}
