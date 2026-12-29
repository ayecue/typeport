use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Poll, Wake};

use duplex_core::{Capabilities, ErrorCode, Role, Side};
use duplex_local_messaging::{PortReceiver, PortSender};
use duplex_relay::{Relay, RelayError};
use duplex_test_support::frames::{Frame, Slice};
use duplex_test_support::future::Executor;
use duplex_test_support::{ManualScheduler, Memory, MemoryQueue};
use duplex_transport::{CompletionMode, Driver, Submission, Transport};
use typecast_stream::OutboundRecord;

use super::{CHANNEL, CONNECTION, CalculatorFixture};

pub const CAPACITY_RETRY: std::time::Duration = std::time::Duration::from_millis(10);
pub const MAX_UNSENT_BYTES: usize = 16 * 1024 * 1024;

pub struct SingleRoleDriver<S> {
    scheduler: ManualScheduler,
    side: std::marker::PhantomData<S>,
    pub on_capacity: Cell<Option<Box<dyn FnOnce()>>>,
    pub queued_bytes: Cell<usize>,
}

impl<S: Side> Default for SingleRoleDriver<S> {
    fn default() -> Self {
        Self {
            scheduler: ManualScheduler::default(),
            side: std::marker::PhantomData,
            on_capacity: Cell::default(),
            queued_bytes: Cell::default(),
        }
    }
}

impl<S: Side> SingleRoleDriver<S> {
    pub fn check_registration() {
        let transport = Transport::prepare(
            Self::default(),
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();
        let result =
            duplex_relay::Relay::try_spawn_channel(&transport, CHANNEL, S::Opposite::ROLE, |_| {
                panic!("unexpected port for unsupported role")
            });

        assert!(matches!(result, Err(RelayError::UnsupportedRole)));
        assert!(!transport.has_channel(CHANNEL, S::Opposite::ROLE));

        let _relay =
            duplex_relay::Relay::try_spawn_channel(&transport, CHANNEL, S::ROLE, drop).unwrap();

        assert!(transport.has_channel(CHANNEL, S::ROLE));
    }
}

impl<S: Side> Driver for SingleRoleDriver<S> {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: Capabilities = match S::ROLE {
        Role::Client => Capabilities::CLIENT,
        Role::Provider => Capabilities::PROVIDER,
    };
    const COMPLETION: CompletionMode = CompletionMode::Tracked;

    fn start(
        &self,
        _: duplex_transport::WeakTransport<Self>,
    ) -> Result<(), duplex_transport::StartError> {
        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "single-role"
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.scheduler
    }

    fn queued_bytes(&self) -> usize {
        if let Some(hook) = self.on_capacity.take() {
            hook();
        }

        self.queued_bytes.get()
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn submit(&self, _: OutboundRecord, _: u64) -> Submission {
        panic!("unexpected submission")
    }
}

#[derive(Default)]
pub struct WakeRecorder(AtomicBool);

impl WakeRecorder {
    pub fn was_woken(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Wake for WakeRecorder {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub struct RelayedProvider {
    relay: Relay<Memory>,
    sender: Option<PortSender>,
    receiver: PortReceiver,
    pub transport: Transport<Memory>,
    pub queue: MemoryQueue,
    _client: Transport<Memory>,
}

impl RelayedProvider {
    pub fn spawn_with_batch<D: Driver>(
        transport: &Transport<D>,
        batch: &Slice,
    ) -> (Relay<D>, PortSender, PortReceiver) {
        let mut port = None;
        let mut relay =
            duplex_relay::Relay::spawn_channel(transport, CHANNEL, Role::Provider, |p| {
                port = Some(p);
            });
        let (mut sender, receiver) = port.unwrap().split();

        assert_eq!(
            Executor::poll(&mut Box::pin(sender.send(&batch.encode()))),
            Poll::Ready(Ok(()))
        );
        assert!(Executor::poll(&mut relay).is_pending());

        (relay, sender, receiver)
    }

    pub fn create() -> Self {
        let (client, transport, queue) = Memory::create_transports();
        let mut port = None;
        let relay =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |task_port| {
                port = Some(task_port);
            });
        let (sender, receiver) = port.expect("missing relay port").split();

        Self {
            relay,
            sender: Some(sender),
            receiver,
            transport,
            queue,
            _client: client,
        }
    }

    pub fn create_response(id: u32) -> Frame {
        Frame::ResponseEnd { id, body: vec![2] }
    }

    pub fn create_close(reason: ErrorCode) -> Frame {
        Frame::Close {
            reason: reason.into(),
        }
    }

    pub fn try_send(&mut self, frame: Frame) -> bool {
        self.try_send_batch(&CalculatorFixture::create_batch(
            Role::Provider,
            CONNECTION,
            vec![frame],
        ))
    }

    fn try_send_batch(&mut self, batch: &Slice) -> bool {
        self.sender.as_mut().is_some_and(|sender| {
            matches!(
                Executor::poll(&mut Box::pin(sender.send(&batch.encode()))),
                Poll::Ready(Ok(()))
            )
        })
    }

    pub fn send_batch(&mut self, batch: &Slice) {
        assert!(self.try_send_batch(batch));
    }

    pub fn send(&mut self, frame: Frame) {
        assert!(self.try_send(frame));
    }

    pub fn inject_request(&self, id: u32) {
        let batch = CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![CalculatorFixture::create_add_request(id, 1, 1)],
        )
        .encode();

        self.queue.post(Role::Provider, batch);
        self.queue.deliver();
    }

    pub fn expect_request(&mut self, id: u32) {
        let reference_batch = CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![CalculatorFixture::create_add_request(id, 1, 1)],
        )
        .encode();

        assert_eq!(
            Executor::poll(&mut Box::pin(self.receiver.receive())),
            Poll::Ready(Some(reference_batch))
        );
    }

    pub fn expect_disconnect(&mut self, reason: ErrorCode) {
        let close = CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![Self::create_close(reason)],
        );

        assert_eq!(
            Executor::poll(&mut Box::pin(self.receiver.receive())),
            Poll::Ready(Some(close.encode()))
        );
        assert_eq!(
            Executor::poll(&mut Box::pin(self.receiver.receive())),
            Poll::Ready(None)
        );
    }

    pub fn poll_flush(&mut self) -> Poll<()> {
        let sender = self.sender.as_mut().expect("missing port sender");

        Executor::poll(&mut Box::pin(sender.flush()))
            .map(|result| result.expect("port disconnected"))
    }

    pub fn drop_relay(self) -> Transport<Memory> {
        self.transport
    }

    pub fn drop_sender(&mut self) {
        self.sender = None;
    }

    pub fn poll_completion(&mut self) -> Poll<()> {
        Executor::poll(&mut self.relay)
    }

    pub fn take_sender(&mut self) -> PortSender {
        self.sender.take().unwrap()
    }

    pub fn poll_with_waker(&mut self, waker: &std::task::Waker) -> Poll<()> {
        std::pin::Pin::new(&mut self.relay).poll(&mut std::task::Context::from_waker(waker))
    }

    pub fn take_frames(&self) -> Vec<Frame> {
        let frames = self
            .queue
            .queued_slices()
            .into_iter()
            .flat_map(|slice| slice.frames)
            .collect();

        self.queue.take_batches();

        frames
    }

    pub fn poll_flush_with_waker(&mut self, waker: &std::task::Waker) -> Poll<()> {
        let sender = self.sender.as_mut().expect("missing port sender");

        std::pin::pin!(sender.flush())
            .poll(&mut std::task::Context::from_waker(waker))
            .map(|result| result.expect("port disconnected"))
    }

    pub fn poll_receive_with_waker(&mut self, waker: &std::task::Waker) -> Poll<Option<Vec<u8>>> {
        std::pin::pin!(self.receiver.receive()).poll(&mut std::task::Context::from_waker(waker))
    }

    pub fn check_rotation(reserve: bool) {
        let (_client, transport, queue) = Memory::create_transports();
        let mut peers = [Role::Client, Role::Provider].map(|role| {
            let mut port = None;
            let relay =
                duplex_relay::Relay::spawn_channel(&transport, CHANNEL, role, |p| port = Some(p));
            let (sender, receiver) = port.unwrap().split();
            let bytes =
                CalculatorFixture::create_batch(role, CONNECTION, vec![Self::create_response(0)])
                    .encode();

            (relay, sender, receiver, bytes)
        });
        let mut counts = [0; 2];

        queue.stall(Role::Provider, MAX_UNSENT_BYTES);
        for _ in 0..32 {
            for (relay, sender, _, bytes) in &mut peers {
                let _ = Executor::poll(&mut Box::pin(sender.send(bytes)));

                assert!(Executor::poll(relay).is_pending());
            }

            if reserve {
                queue.stall(Role::Provider, MAX_UNSENT_BYTES - 1);
                transport.downgrade().resume_writes();
            }

            queue.stall(Role::Provider, MAX_UNSENT_BYTES - peers[0].3.len());
            transport.downgrade().resume_writes();

            let slices = queue.queued_slices();

            assert_eq!(slices.len(), 1);
            counts[usize::from(slices[0].sender == Role::Client as u8)] += 1;
            queue.take_batches();
            queue.stall(Role::Provider, MAX_UNSENT_BYTES);
        }

        assert_eq!(counts, [16, 16]);
    }

    pub fn check_close_completion(reason: ErrorCode) {
        let mut provider = Self::create();
        let transport = provider.transport.clone();

        provider.queue.defer_completion(Role::Provider);
        provider.send(Self::create_response(1));
        if reason == ErrorCode::ConnectionLoss {
            provider.drop_sender();
        } else {
            transport.close_all(reason);
        }

        let mut drain = Box::pin(transport.drain());

        assert!(Executor::poll(&mut drain).is_pending());
        assert!(provider.poll_completion().is_pending());
        assert_eq!(provider.take_frames(), [Self::create_response(1)]);
        assert!(Executor::poll(&mut drain).is_pending());
        transport.driver().complete_write();
        assert!(Executor::poll(&mut drain).is_pending());
        assert!(provider.poll_completion().is_pending());
        assert_eq!(provider.take_frames(), [Self::create_close(reason)]);
        assert!(Executor::poll(&mut drain).is_pending());
        transport.driver().complete_write();
        assert!(matches!(Executor::poll(&mut drain), Poll::Ready(Ok(()))));
        assert!(provider.poll_completion().is_ready());
    }
}
