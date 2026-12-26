use std::cell::Cell;
use std::io;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use tokio::io::{AsyncWrite, AsyncWriteExt};

type Writer = Box<dyn AsyncWrite + Unpin>;

/// `Process::stop` closes the input after the transport flushes channel `Close` frames.
pub(in crate::process::host) struct Stdin {
    writer: Cell<Option<Writer>>,
}

impl Stdin {
    pub(in crate::process::host) fn create(
        writer: impl AsyncWrite + Unpin + 'static,
    ) -> (Rc<Self>, StdinWriter) {
        let stdin = Rc::new(Self {
            writer: Cell::new(Some(Box::new(writer))),
        });

        (Rc::clone(&stdin), StdinWriter(stdin))
    }

    pub(in crate::process::host) async fn close(&self) {
        let writer = self.writer.take();

        if let Some(mut writer) = writer {
            let _ = writer.shutdown().await;
        }
    }

    fn poll_writer<T>(
        &self,
        poll: impl FnOnce(Pin<&mut Writer>) -> Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        match self.writer.take() {
            Some(mut writer) => {
                let result = poll(Pin::new(&mut writer));

                self.writer.set(Some(writer));

                result
            }
            None => Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the worker's input is closed",
            ))),
        }
    }
}

pub(in crate::process::host) struct StdinWriter(pub(in crate::process::host) Rc<Stdin>);

impl AsyncWrite for StdinWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.0
            .poll_writer(|writer| writer.poll_write(context, bytes))
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.0.poll_writer(|writer| writer.poll_flush(context))
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.0.poll_writer(|writer| writer.poll_shutdown(context))
    }
}
