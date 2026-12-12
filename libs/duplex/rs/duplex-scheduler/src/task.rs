use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Wake, Waker};
use std::thread::{self, ThreadId};

use crate::Scheduler;

pub type LocalTask = Pin<Box<dyn Future<Output = ()>>>;

type Defer = Box<dyn Fn(Box<dyn FnOnce()>)>;

thread_local! {
    static TASKS: RefCell<HashMap<u64, Rc<DeferredTask>>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

pub struct DeferredTask {
    future: RefCell<Option<LocalTask>>,
    is_queued: Cell<bool>,
    defer: Defer,
    waker: Waker,
}

impl DeferredTask {
    pub fn spawn<S: Scheduler>(scheduler: &S, task: LocalTask) {
        let scheduler = scheduler.clone();
        let id = NEXT_ID.with(|next| next.replace(next.get() + 1));
        let task = Rc::new(Self {
            future: RefCell::new(Some(task)),
            is_queued: Cell::new(false),
            defer: Box::new(move |poll| scheduler.defer(poll)),
            waker: Waker::from(Arc::new(TaskWaker {
                thread: thread::current().id(),
                id,
            })),
        });

        TASKS.with(|tasks| tasks.borrow_mut().insert(id, Rc::clone(&task)));
        task.queue(id);
    }

    fn queue(self: &Rc<Self>, id: u64) {
        if self.is_queued.replace(true) {
            return;
        }

        let task = Rc::clone(self);

        (self.defer)(Box::new(move || task.poll(id)));
    }

    fn poll(&self, id: u64) {
        self.is_queued.set(false);

        let Some(mut future) = self.future.borrow_mut().take() else {
            return;
        };

        if future
            .as_mut()
            .poll(&mut Context::from_waker(&self.waker))
            .is_ready()
        {
            TASKS.with(|tasks| tasks.borrow_mut().remove(&id));
        } else {
            self.future.replace(Some(future));
        }
    }
}

struct TaskWaker {
    thread: ThreadId,
    id: u64,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        assert_eq!(
            thread::current().id(),
            self.thread,
            "a task of a deferring scheduler is woken on its own thread only"
        );

        let task = TASKS.with(|tasks| tasks.borrow().get(&self.id).cloned());

        if let Some(task) = task {
            task.queue(self.id);
        }
    }
}
