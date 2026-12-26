use duplex_scheduler::Clock;

pub(crate) trait DispatchSource {
    fn clock(&self) -> &impl Clock;
    fn has_capacity(&self) -> bool;
    fn request_capacity(&self);
    fn resume_reads(&self);
}
