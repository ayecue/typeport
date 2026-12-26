use crate::definition::ErrorCode;

pub(crate) trait CapacitySchedule {
    fn driver_bytes(&self) -> usize;
    fn request_capacity(&self);
    fn resume_dispatch(&self);
    fn refresh_capacity(&self);
    fn defer_capacity(&self);
}

pub(crate) trait FlushScheduleTarget {
    fn has_ended(&self) -> bool;
    fn finish(&self, reason: ErrorCode, failure: Option<crate::FailureCategory>);
    fn schedule_delivery(&self, allow_flush: bool);
    fn create_capacity_retry(&self) -> impl FnOnce() + 'static;
    fn defer_capacity(&self);
    fn defer_flush(&self);
}
