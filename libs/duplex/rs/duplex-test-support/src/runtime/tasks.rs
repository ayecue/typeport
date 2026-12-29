use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::MemoryQueue;
use crate::future::Executor;

type Task = Pin<Box<dyn Future<Output = ()>>>;

#[derive(Clone, Default)]
pub struct TaskQueue(Rc<RefCell<Vec<Task>>>);

impl TaskQueue {
    pub fn spawn(&self, future: impl Future<Output = ()> + 'static) {
        self.0.borrow_mut().push(Box::pin(future));
    }

    pub fn poll(&self) -> bool {
        let tasks = std::mem::take(&mut *self.0.borrow_mut());
        let count = tasks.len();
        let pending_tasks: Vec<Task> = tasks
            .into_iter()
            .filter_map(|mut task| Executor::poll(&mut task).is_pending().then_some(task))
            .collect();
        let has_completed_tasks = pending_tasks.len() < count;

        self.0.borrow_mut().extend(pending_tasks);

        has_completed_tasks
    }

    pub fn run(&self, queue: &MemoryQueue) {
        loop {
            let step_count = queue.deliver();
            let has_completed_tasks = self.poll();

            if step_count == 0 && !has_completed_tasks {
                return;
            }
        }
    }
}
