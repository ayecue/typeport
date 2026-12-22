use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Transport};
use duplex_driver_stream::StreamDriver;
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::{Adder, calculator_client, calculator_provider};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub const STREAM_BYTES: usize = 1024;

pub const SETTLE_DELAY: Duration = Duration::from_millis(20);

pub fn create_transports() -> (Transport<StreamDriver>, Transport<StreamDriver>) {
    let (near, far) = tokio::io::duplex(STREAM_BYTES);
    let (near_reader, near_writer) = tokio::io::split(near);
    let (far_reader, far_writer) = tokio::io::split(far);

    (
        StreamDriver::create_transport(near_reader, near_writer),
        StreamDriver::create_transport(far_reader, far_writer),
    )
}

pub fn create_pair() -> (
    Channel<calculator_client::User, StreamDriver>,
    Channel<calculator_provider::Calculator, StreamDriver>,
) {
    let (near, far) = create_transports();
    let user = Channel::new(&near, ChannelOptions::without_health_checks());
    let calculator = Channel::new(&far, ChannelOptions::without_health_checks());

    Adder.attach(&calculator);

    (user, calculator)
}

/// Holds every write until `broken` is set, then fails them, as a socket that stalls and then closes.
pub struct BreakableWriter {
    pub broken: Rc<Cell<bool>>,
    pub waker: Rc<RefCell<Option<Waker>>>,
}

impl BreakableWriter {
    pub fn poll_broken<T>(&self, context: &Context<'_>) -> Poll<std::io::Result<T>> {
        if self.broken.get() {
            return Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()));
        }

        *self.waker.borrow_mut() = Some(context.waker().clone());

        Poll::Pending
    }
}

impl AsyncWrite for BreakableWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        _: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.poll_broken(context)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.poll_broken(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

/// Stops reading for good once `stopped` is set, as a peer that no longer reads its socket.
pub struct StoppableReader<R> {
    reader: R,
    stopped: Rc<Cell<bool>>,
}

impl<R: AsyncRead + Unpin> AsyncRead for StoppableReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.stopped.get() {
            return Poll::Pending;
        }

        Pin::new(&mut self.reader).poll_read(context, buffer)
    }
}

pub fn create_pair_with_stoppable_provider(
    stopped: &Rc<Cell<bool>>,
) -> (
    Channel<calculator_client::User, StreamDriver>,
    Channel<calculator_provider::Calculator, StreamDriver>,
) {
    let (near, far) = tokio::io::duplex(STREAM_BYTES);
    let (near_reader, near_writer) = tokio::io::split(near);
    let (far_reader, far_writer) = tokio::io::split(far);
    let far_reader = StoppableReader {
        reader: far_reader,
        stopped: Rc::clone(stopped),
    };
    let user = Channel::new(
        &StreamDriver::create_transport(near_reader, near_writer),
        ChannelOptions::without_health_checks(),
    );
    let calculator = Channel::new(
        &StreamDriver::create_transport(far_reader, far_writer),
        ChannelOptions::without_health_checks(),
    );

    Adder.attach(&calculator);

    (user, calculator)
}
