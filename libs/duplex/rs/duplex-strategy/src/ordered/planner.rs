use super::frames::OrderedFrames;
use super::slice::PlannedSlice;

pub trait OrderedPlanner: Default {
    const TARGET_BYTES: usize;

    fn begin(&mut self, ready: &[usize], frames: &[impl OrderedFrames]);
    fn plan<F: OrderedFrames>(
        &mut self,
        frames: &[F],
        slices: &mut Vec<PlannedSlice<F::Connection>>,
    ) -> bool;

    fn plan_route<F: OrderedFrames>(
        &mut self,
        index: usize,
        frames: &[F],
        slices: &mut Vec<PlannedSlice<F::Connection>>,
    );

    fn commit(&mut self, frames: &[impl OrderedFrames]);
    fn flush_threshold(pending_bytes: usize) -> usize;
}
