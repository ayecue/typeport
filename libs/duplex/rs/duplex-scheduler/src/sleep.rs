use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use crate::Scheduler;

pub struct Sleep(Pin<Box<dyn Future<Output = ()>>>);

impl Sleep {
    pub fn new(future: impl Future<Output = ()> + 'static) -> Self {
        Self(Box::pin(future))
    }

    #[must_use]
    pub fn ready() -> Self {
        Self::new(std::future::ready(()))
    }

    pub fn from_scheduler<S: Scheduler>(scheduler: &S, delay: Duration) -> Self {
        Self::from_timer(|fire| scheduler.schedule_timeout(delay, fire))
    }

    pub(crate) fn from_timer<T: 'static>(start: impl FnOnce(Box<dyn FnOnce()>) -> T) -> Self {
        let wake = Rc::new(Wake::default());
        let timer = start({
            let wake = Rc::clone(&wake);

            Box::new(move || wake.fire())
        });

        Self::new(async move {
            std::future::poll_fn(|context| wake.poll(context)).await;

            drop(timer);
        })
    }
}

impl Future for Sleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        self.0.as_mut().poll(context)
    }
}

#[derive(Default)]
struct Wake {
    is_ready: Cell<bool>,
    waker: RefCell<Option<Waker>>,
}

impl Wake {
    fn fire(&self) {
        self.is_ready.set(true);
        if let Some(waker) = self.waker.borrow_mut().take() {
            waker.wake();
        }
    }

    fn poll(&self, context: &Context<'_>) -> Poll<()> {
        if self.is_ready.get() {
            return Poll::Ready(());
        }

        self.waker.replace(Some(context.waker().clone()));

        Poll::Pending
    }
}
