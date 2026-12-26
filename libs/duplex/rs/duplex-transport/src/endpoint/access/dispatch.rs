use super::EndpointTransport;
use crate::Driver;
use crate::dispatch::FragmentMark;
use crate::keys::WorkToken;

impl<D: Driver> EndpointTransport<D> {
    pub fn pause_reads(&self) {
        if self.reason().is_none() && !self.endpoint.paused.replace(true) {
            self.state().pause_reads();
        }
    }

    pub fn resume_reads(&self) {
        if self.endpoint.paused.take() {
            self.state().resume_reads();
        }
    }

    pub fn reject_slice(&self) {
        if self.endpoint.id.get().is_some() {
            self.state().reject_slice();
        }
    }

    pub fn has_queued_work(&self) -> bool {
        self.state().has_queued_work()
    }

    pub fn reserve_fragment_mark(&self) -> Option<FragmentMark> {
        self.endpoint.id.get()?;

        let mark = self.state().reserve_fragment_mark();

        self.endpoint.marks.borrow_mut().push(mark);

        Some(mark)
    }

    pub fn enqueue_at_mark(&self, mark: FragmentMark, work: WorkToken) {
        if let Some(id) = self.endpoint.id.get()
            && self.endpoint.marks.borrow().contains(&mark)
        {
            self.state().enqueue_at_mark(mark, id, work);
        }
    }

    pub fn release_fragment_mark(&self, mark: FragmentMark) {
        let mut marks = self.endpoint.marks.borrow_mut();
        let Some(index) = marks.iter().position(|&entry| entry == mark) else {
            return;
        };

        marks.swap_remove(index);
        drop(marks);
        self.state().release_fragment_mark(mark);
    }

    pub fn enqueue(&self, work: WorkToken) {
        if let Some(id) = self.endpoint.id.get() {
            self.state().enqueue(id, work);
        }
    }

    pub fn resume_dispatch(&self) {
        if self.endpoint.id.get().is_some() {
            self.state().resume_dispatch();
        }
    }
}
