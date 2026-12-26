use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use futures_util::Sink;
use tokio_tungstenite::tungstenite::Bytes;

pub enum FailingSink {
    Closed,
    Write,
    Flush,
}

impl Sink<Bytes> for FailingSink {
    type Error = ();

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(match *self {
            Self::Closed => Err(()),
            _ => Ok(()),
        })
    }

    fn start_send(self: Pin<&mut Self>, _: Bytes) -> Result<(), ()> {
        match *self {
            Self::Closed => unreachable!(),
            Self::Write => Err(()),
            Self::Flush => Ok(()),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        assert!(matches!(*self, Self::Flush));

        Poll::Ready(Err(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }
}

/// Sink that holds flush pending until explicitly released, to test backpressure and Overload.
#[derive(Clone, Default)]
pub struct GatedSink {
    state: Rc<GatedState>,
}

#[derive(Default)]
struct GatedState {
    release: Cell<bool>,
    sent: RefCell<Vec<Bytes>>,
    waker: RefCell<Option<Waker>>,
}

impl GatedSink {
    pub fn release(&self) {
        self.state.release.set(true);
        if let Some(waker) = self.state.waker.borrow_mut().take() {
            waker.wake();
        }
    }

    pub fn sent_count(&self) -> usize {
        self.state.sent.borrow().len()
    }
}

impl Sink<Bytes> for GatedSink {
    type Error = ();

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(self: Pin<&mut Self>, item: Bytes) -> Result<(), ()> {
        self.state.sent.borrow_mut().push(item);

        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), ()>> {
        if self.state.release.get() {
            Poll::Ready(Ok(()))
        } else {
            *self.state.waker.borrow_mut() = Some(cx.waker().clone());

            Poll::Pending
        }
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }
}
