use super::Binding;
use crate::frame::Route;

pub(in crate::output::delivery) struct StoredFrame {
    pub(in crate::output::delivery) binding: Binding,
    pub(in crate::output::delivery) route: Route,
    pub(in crate::output::delivery) key: u32,
    pub(in crate::output::delivery) bytes: Box<[u8]>,
    pub(in crate::output::delivery) ordered_end: Option<u64>,
}

impl StoredFrame {
    pub(in crate::output::delivery) fn is_blocked_by_ordered_output(
        &mut self,
        offset: u64,
        ordered_bytes: usize,
    ) -> bool {
        let end = self
            .ordered_end
            .get_or_insert(offset.wrapping_add(ordered_bytes as u64));

        // The outstanding distance is bounded by the outbox even when the counter wraps.
        end.wrapping_sub(offset).cast_signed() > 0
    }
}
