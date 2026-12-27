use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client_driver_stream::ClientStream;
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::{Adder, calculator_client, calculator_provider};
use duplex_transport::{ClientProviderPair, Transport};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub const STREAM_BYTES: usize = 1024;

pub const SETTLE_DELAY: Duration = Duration::from_millis(20);

pub type MixedTransport = Transport<StreamDriver<ClientProviderPair<ClientStream, ProviderStream>>>;
type ClientDriver = StreamDriver<ClientStream>;
type ProviderDriver = StreamDriver<ProviderStream>;

pub struct StreamFixture;

impl StreamFixture {
    pub fn create_transports() -> (Transport<ClientDriver>, Transport<ProviderDriver>) {
        let (near, far) = tokio::io::duplex(STREAM_BYTES);
        let (near_reader, near_writer) = tokio::io::split(near);
        let (far_reader, far_writer) = tokio::io::split(far);

        (
            ClientStream::prepare(near_reader, near_writer, StreamOptions::default())
                .start()
                .unwrap(),
            ProviderStream::prepare(far_reader, far_writer, StreamOptions::default())
                .start()
                .unwrap(),
        )
    }

    pub fn create_mixed() -> (MixedTransport, MixedTransport) {
        let (near, far) = tokio::io::duplex(STREAM_BYTES);
        let [near, far] = [near, far].map(|stream| {
            let (reader, writer) = tokio::io::split(stream);

            StreamDriver::prepare(
                ClientProviderPair::new(ClientStream, ProviderStream),
                reader,
                writer,
                StreamOptions::default(),
            )
            .start()
            .unwrap()
        });

        (near, far)
    }

    pub fn create_pair(
        stopped: Option<Rc<Cell<bool>>>,
    ) -> (
        duplex_client::ClientChannel<calculator_client::User, ClientDriver>,
        duplex_provider::ProviderChannel<calculator_provider::Calculator, ProviderDriver>,
    ) {
        let (near, far) = tokio::io::duplex(STREAM_BYTES);
        let (reader, writer) = tokio::io::split(near);
        let near = ClientStream::prepare(reader, writer, StreamOptions::default());
        let (reader, writer) = tokio::io::split(far);
        let reader = StoppableReader {
            reader,
            stopped: stopped.unwrap_or_default(),
        };
        let far = ProviderStream::prepare(reader, writer, StreamOptions::default());
        let user =
            duplex_client::Client::new(near.transport(), ChannelOptions::without_health_checks())
                .connect()
                .unwrap();
        let mut calculator = duplex_provider::Provider::new(
            far.transport(),
            ChannelOptions::without_health_checks(),
        );

        Adder.attach(&mut calculator);

        let calculator = calculator.listen().unwrap();

        near.start().unwrap();
        far.start().unwrap();

        (user, calculator)
    }
}

/// Holds every write until `broken` is set, then fails them, as a socket that stalls and then closes.
pub struct BreakableWriter {
    pub broken: Rc<Cell<bool>>,
    pub waker: Rc<RefCell<Option<Waker>>>,
    pub accept_writes: bool,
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
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.accept_writes {
            return Poll::Ready(Ok(bytes.len().min(2)));
        }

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
