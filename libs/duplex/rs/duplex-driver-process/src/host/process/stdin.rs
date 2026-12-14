use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, ready};

use tokio::io::AsyncWrite;

type Writer = Box<dyn AsyncWrite + Unpin>;

/// `Process::stop` closes the input after the transport flushes channel `Close` frames.
pub(super) struct Stdin {
    writer: RefCell<Option<Writer>>,
    has_close_request: Cell<bool>,
    is_busy: Cell<bool>,
}

impl Stdin {
    pub(super) fn create(writer: impl AsyncWrite + Unpin + 'static) -> (Rc<Self>, StdinWriter) {
        let stdin = Rc::new(Self {
            writer: RefCell::new(Some(Box::new(writer))),
            has_close_request: Cell::new(false),
            is_busy: Cell::new(false),
        });

        (Rc::clone(&stdin), StdinWriter(stdin))
    }

    pub(super) async fn request_close(&self) {
        self.has_close_request.set(true);
        tokio::task::yield_now().await;
        if !self.is_busy.get() {
            self.close().await;
        }
    }

    pub(super) async fn close(&self) {
        let writer = self.writer.borrow_mut().take();

        if let Some(mut writer) = writer {
            let _ = poll_fn(|context| Pin::new(&mut writer).poll_shutdown(context)).await;
        }
    }

    pub(super) fn poll_write(
        &self,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.is_busy.set(true);

        self.poll_writer(|writer| writer.poll_write(context, bytes))
    }

    pub(super) fn poll_flush(&self, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.poll_writer(|writer| writer.poll_flush(context)))?;
        self.is_busy.set(false);
        if self.has_close_request.get() {
            ready!(self.poll_writer(|writer| writer.poll_shutdown(context)))?;
            self.writer.borrow_mut().take();
        }

        Poll::Ready(Ok(()))
    }

    pub(super) fn poll_shutdown(&self, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_writer(|writer| writer.poll_shutdown(context))
    }

    fn poll_writer<T>(
        &self,
        poll: impl FnOnce(Pin<&mut Writer>) -> Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        match &mut *self.writer.borrow_mut() {
            Some(writer) => poll(Pin::new(writer)),
            None => Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the worker's input is closed",
            ))),
        }
    }
}

pub(super) struct StdinWriter(pub(super) Rc<Stdin>);

impl AsyncWrite for StdinWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.0.poll_write(context, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.0.poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.0.poll_shutdown(context)
    }
}
