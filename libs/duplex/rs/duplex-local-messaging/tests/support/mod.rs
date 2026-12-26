use std::task::{Context, Poll, Waker};

pub struct Task;

impl Task {
    pub fn poll<F: Future>(future: F) -> Poll<F::Output> {
        std::pin::pin!(future).poll(&mut Context::from_waker(Waker::noop()))
    }

    pub fn complete<F: Future>(future: F) -> F::Output {
        let Poll::Ready(value) = Self::poll(future) else {
            panic!("expected immediate completion")
        };

        value
    }
}
