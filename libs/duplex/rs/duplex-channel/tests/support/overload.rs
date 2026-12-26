use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use duplex_channel::{Channel, ChannelOptions, Limits, ResponseStream};
use duplex_client::ClientChannel;
use duplex_core::Role;
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::calculator_client::{Log, Phase, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, MemoryQueue};
use duplex_transport::Error;

use super::streams::WINDOW;

pub type ChannelPair = (
    ClientChannel<User, Memory>,
    ProviderChannel<Calculator, Memory>,
    MemoryQueue,
);

pub struct OverloadFixture;

impl OverloadFixture {
    pub const CAPACITY_RETRY: Duration = Duration::from_millis(10);
    pub const MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;

    pub fn create_pair() -> ChannelPair {
        Memory::create_pair_with_options(ChannelOptions {
            health_check: None,
            stream_window: Some(WINDOW),
            ..ChannelOptions::default()
        })
    }

    /// The client's `Open` is sent before its transport stalls.
    pub fn create_pair_with_stalled_client(capacity: usize) -> ChannelPair {
        let (user, calculator, queue) = Self::create_pair();

        queue.run_tasks();
        queue.stall(Role::Client, Self::MAX_BUFFERED_BYTES - capacity);

        (user, calculator, queue)
    }

    pub fn send_log(user: &Channel<User, Memory>, text: &str) -> Result<(), Error> {
        user.send(&Log { text: text.into() })
    }

    pub fn advance_to_retry(queue: &MemoryQueue) {
        queue.advance(Self::CAPACITY_RETRY);
        queue.deliver();
    }

    pub fn create_pair_with_incoming_limit(incoming_items: usize) -> ChannelPair {
        Memory::create_pair_with_options(ChannelOptions {
            health_check: None,
            stream_window: Some(WINDOW),
            limits: Limits {
                incoming_items,
                ..Limits::DEFAULT
            },
            ..ChannelOptions::default()
        })
    }

    pub fn find_frames(queue: &MemoryQueue) -> Vec<Frame> {
        queue
            .queued_slices()
            .into_iter()
            .flat_map(|slice| slice.frames)
            .collect()
    }

    pub fn take_items(stream: &mut ResponseStream<Phase, u64, u32>) -> Vec<u32> {
        std::iter::from_fn(|| match Executor::poll(&mut pin!(stream.next())) {
            Poll::Ready(item) => item.map(|item| item.expect("each response item is readable")),
            Poll::Pending => None,
        })
        .collect()
    }

    pub fn check_direct_write(cancellations: usize) {
        let (user, _calculator, queue) = Self::create_pair();

        queue.deliver();

        let requests: Vec<_> = (0..cancellations)
            .map(|_| {
                user.send(&duplex_test_support::fixtures::calculator_client::Add { a: 1, b: 2 })
                    .unwrap()
            })
            .collect();

        queue.take();

        let mut port = None;
        let mut relay = duplex_relay::Relay::spawn_channel(
            &queue.transport(Role::Client),
            super::CHANNEL,
            Role::Provider,
            |p| {
                port = Some(p);
            },
        );
        let (mut sender, _receiver) = port.unwrap().split();
        let bytes = super::CalculatorFixture::create_batch(
            Role::Provider,
            super::CONNECTION,
            vec![Frame::ResponseEnd {
                id: 0,
                body: vec![6],
            }],
        )
        .encode();

        queue.stall(Role::Client, Self::MAX_BUFFERED_BYTES);
        assert_eq!(
            Executor::poll(&mut pin!(sender.send(&bytes))),
            Poll::Ready(Ok(()))
        );
        assert!(Executor::poll(&mut relay).is_pending());
        drop(requests);
        queue.stall(Role::Client, Self::MAX_BUFFERED_BYTES - bytes.len());
        assert_eq!(
            Self::send_log(&user, "direct"),
            Err(Error::Rejection(duplex_core::ErrorCode::Overload))
        );
        assert_eq!(queue.queued_slices(), []);
        for _ in 0..2 {
            queue.stall(Role::Client, Self::MAX_BUFFERED_BYTES - bytes.len());
            queue.advance(Self::CAPACITY_RETRY);
            queue.run_tasks();
        }

        assert_eq!(
            Executor::poll(&mut pin!(sender.flush())),
            Poll::Ready(Ok(()))
        );
    }
}
