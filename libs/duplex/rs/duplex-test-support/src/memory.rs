use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use duplex_core::{
    Channel, ChannelOptions, Driver, Peer, ProtocolCodec, Role, Transport, WeakTransport,
};
use typecast_binary::Binary;
use typecast_core::Encode;
use typecast_stream::OutboundRecord;

use super::frames::{AliasTable, Slice};
use super::future::poll;
use super::scheduler::ManualScheduler;

pub struct Memory {
    queue: MemoryQueue,
    remote_index: usize,
}

#[derive(Clone, Default)]
pub struct MemoryQueue(Rc<Queue>);

#[derive(Default)]
struct Queue {
    batches: RefCell<VecDeque<PostedBatch>>,
    aliases: RefCell<[AliasTable; 2]>,
    scheduler: ManualScheduler,
    peers: RefCell<[Option<AttachedPeer>; 2]>,
    is_sealed: std::cell::Cell<bool>,
    pause_flags: std::cell::Cell<[bool; 2]>,
    queued_bytes: std::cell::Cell<[Option<usize>; 2]>,
}

struct PostedBatch {
    destination_index: usize,
    batch: Rc<[u8]>,
    slices: Vec<Slice>,
}

struct AttachedPeer {
    role: Role,
    transport: WeakTransport<Memory>,
}

impl Memory {
    pub fn create_pair<Client, Provider>()
    -> (Channel<Client, Self>, Channel<Provider, Self>, MemoryQueue)
    where
        Client: Peer<OpenPayload = ()>,
        Provider: Peer<OpenPayload = ()>,
        Client::Protocol: ProtocolCodec<Binary>,
        Provider::Protocol: ProtocolCodec<Binary>,
    {
        Self::create_pair_with_options::<Client, Provider>(ChannelOptions::default())
    }

    pub fn create_pair_with_options<Client, Provider>(
        options: ChannelOptions,
    ) -> (Channel<Client, Self>, Channel<Provider, Self>, MemoryQueue)
    where
        Client: Peer<OpenPayload = ()>,
        Provider: Peer<OpenPayload = ()>,
        Client::Protocol: ProtocolCodec<Binary>,
        Provider::Protocol: ProtocolCodec<Binary>,
    {
        Self::create_pair_between::<Client, Provider>(options, options)
    }

    pub fn create_connected_pair<Client, Provider>()
    -> (Channel<Client, Self>, Channel<Provider, Self>, MemoryQueue)
    where
        Client: Peer<OpenPayload = ()>,
        Provider: Peer<OpenPayload = ()>,
        Client::Protocol: ProtocolCodec<Binary>,
        Provider::Protocol: ProtocolCodec<Binary>,
    {
        Self::create_connected_pair_with_options::<Client, Provider>(ChannelOptions::default())
    }

    pub fn create_connected_pair_with_options<Client, Provider>(
        options: ChannelOptions,
    ) -> (Channel<Client, Self>, Channel<Provider, Self>, MemoryQueue)
    where
        Client: Peer<OpenPayload = ()>,
        Provider: Peer<OpenPayload = ()>,
        Client::Protocol: ProtocolCodec<Binary>,
        Provider::Protocol: ProtocolCodec<Binary>,
    {
        let (client, provider, queue) = Self::create_pair_with_options::<Client, Provider>(options);

        queue.deliver();

        (client, provider, queue)
    }

    #[must_use]
    pub fn create_transports() -> (Transport<Self>, Transport<Self>, MemoryQueue) {
        let queue = MemoryQueue::default();
        let client = queue.create_transport(0, Role::Client);
        let provider = queue.create_transport(1, Role::Provider);

        (client, provider, queue)
    }

    #[cfg(feature = "security")]
    #[must_use]
    pub fn create_secure_transports(
        client: duplex_core::Security,
        provider: duplex_core::Security,
    ) -> (Transport<Self>, Transport<Self>, MemoryQueue) {
        let queue = MemoryQueue::default();

        queue.0.is_sealed.set(true);

        let provider = queue.create_secure_transport(1, Role::Provider, provider);
        let client = queue.create_secure_transport(0, Role::Client, client);

        (client, provider, queue)
    }

    pub fn create_pair_between<Client, Provider>(
        client: ChannelOptions,
        provider: ChannelOptions,
    ) -> (Channel<Client, Self>, Channel<Provider, Self>, MemoryQueue)
    where
        Client: Peer<OpenPayload = ()>,
        Provider: Peer<OpenPayload = ()>,
        Client::Protocol: ProtocolCodec<Binary>,
        Provider::Protocol: ProtocolCodec<Binary>,
    {
        assert_eq!(
            (Client::ROLE, Provider::ROLE),
            (Role::Client, Role::Provider)
        );

        let queue = MemoryQueue::default();
        let client = Channel::new(&queue.create_transport(0, Role::Client), client);
        let provider = Channel::new(&queue.create_transport(1, Role::Provider), provider);

        (client, provider, queue)
    }

    pub fn open_pair<Client, Provider>(
        options: ChannelOptions,
        open_payload: &Client::OpenPayload,
    ) -> (Channel<Client, Self>, Channel<Provider, Self>, MemoryQueue)
    where
        Client: Peer,
        Provider: Peer<OpenPayload = ()>,
        Client::Protocol: ProtocolCodec<Binary>,
        Provider::Protocol: ProtocolCodec<Binary>,
        Client::OpenPayload: Encode<Binary>,
    {
        assert_eq!(
            (Client::ROLE, Provider::ROLE),
            (Role::Client, Role::Provider)
        );

        let queue = MemoryQueue::default();
        let client = Channel::open(
            &queue.create_transport(0, Role::Client),
            options,
            open_payload,
        )
        .expect("the open payload encodes");
        let provider = Channel::new(&queue.create_transport(1, Role::Provider), options);

        (client, provider, queue)
    }
}

impl MemoryQueue {
    pub fn deliver(&self) -> usize {
        let mut steps = 0;

        while self.step() {
            steps += 1;
        }

        steps
    }

    pub fn drive<F: Future>(&self, future: F) -> F::Output {
        let mut future = pin!(future);

        loop {
            if let Poll::Ready(output) = poll(&mut future) {
                return output;
            }

            assert!(self.deliver() > 0, "the future waits for no batch");
        }
    }

    pub fn drive_with<F: Future>(&self, future: F, mut round_callback: impl FnMut()) -> F::Output {
        const ROUNDS: usize = 100_000;
        let mut future = pin!(future);

        for _ in 0..ROUNDS {
            if let Poll::Ready(output) = poll(&mut future) {
                return output;
            }

            round_callback();
            self.deliver();
        }

        panic!("the future still waits after {ROUNDS} rounds");
    }

    pub fn step(&self) -> bool {
        self.step_bytes().is_some()
    }

    pub fn deliver_bytes(&self) -> Vec<Vec<u8>> {
        std::iter::from_fn(|| self.step_bytes().map(|batch| batch.to_vec())).collect()
    }

    pub fn seal(&self) {
        self.0.is_sealed.set(true);
    }

    fn step_bytes(&self) -> Option<Rc<[u8]>> {
        self.run_tasks();

        let PostedBatch {
            destination_index: destination,
            batch,
            ..
        } = self.0.batches.borrow_mut().pop_front()?;
        let transport = self.0.peers.borrow()[destination]
            .as_ref()
            .map(|peer| peer.transport.clone());

        if let Some(transport) = transport {
            transport.receive(Rc::clone(&batch));
        }

        Some(batch)
    }

    pub fn run_tasks(&self) {
        while self.run_task() {}
    }

    pub fn run_task(&self) -> bool {
        self.0.scheduler.run_task()
    }

    pub fn post(&self, role: Role, batch: Vec<u8>) {
        if let Some(destination) = self.find_peer_index(role) {
            self.push(destination, batch.into());
        }
    }

    #[must_use]
    pub fn queued_batches(&self) -> Vec<Vec<u8>> {
        self.run_tasks();

        self.0
            .batches
            .borrow()
            .iter()
            .map(|entry| entry.batch.to_vec())
            .collect()
    }

    #[must_use]
    pub fn queued_slices(&self) -> Vec<Slice> {
        self.run_tasks();

        self.0
            .batches
            .borrow()
            .iter()
            .flat_map(|entry| entry.slices.iter().cloned())
            .collect()
    }

    pub fn take(&self) -> Vec<Vec<u8>> {
        self.run_tasks();

        self.take_batches()
    }

    pub fn advance(&self, duration: Duration) {
        self.0.scheduler.advance(duration);
    }

    #[must_use]
    pub fn is_paused(&self, role: Role) -> bool {
        self.find_peer_index(role)
            .is_some_and(|index| self.0.pause_flags.get()[index])
    }

    /// The driver of `role` reports `queued_bytes` plus the batches it sends from now on.
    pub fn stall(&self, role: Role, queued_bytes: usize) {
        self.set_queued_bytes(role, Some(queued_bytes));
    }

    pub fn resume(&self, role: Role) {
        self.set_queued_bytes(role, None);
    }

    fn set_queued_bytes(&self, role: Role, queued_bytes: Option<usize>) {
        let index = self
            .find_peer_index(role)
            .expect("the role has a transport");
        let mut counts = self.0.queued_bytes.get();

        counts[index] = queued_bytes;
        self.0.queued_bytes.set(counts);
    }

    fn find_peer_index(&self, role: Role) -> Option<usize> {
        self.0
            .peers
            .borrow()
            .iter()
            .position(|peer| peer.as_ref().is_some_and(|peer| peer.role == role))
    }

    fn set_pause(&self, index: usize, is_paused: bool) {
        let mut flags = self.0.pause_flags.get();

        flags[index] = is_paused;
        self.0.pause_flags.set(flags);
    }

    #[must_use]
    pub fn timers(&self) -> Vec<Duration> {
        self.0.scheduler.intervals()
    }

    pub fn take_batches(&self) -> Vec<Vec<u8>> {
        self.0
            .batches
            .borrow_mut()
            .drain(..)
            .map(|entry| entry.batch.to_vec())
            .collect()
    }

    fn create_transport(&self, index: usize, role: Role) -> Transport<Memory> {
        let transport = Transport::new(|_| Memory {
            queue: self.clone(),
            remote_index: 1 - index,
        });

        self.0.peers.borrow_mut()[index] = Some(AttachedPeer {
            role,
            transport: transport.downgrade(),
        });

        transport
    }

    #[cfg(feature = "security")]
    fn create_secure_transport(
        &self,
        index: usize,
        role: Role,
        security: duplex_core::Security,
    ) -> Transport<Memory> {
        let transport = Transport::with_security(
            |_| Memory {
                queue: self.clone(),
                remote_index: 1 - index,
            },
            security,
        );

        self.0.peers.borrow_mut()[index] = Some(AttachedPeer {
            role,
            transport: transport.downgrade(),
        });

        transport
    }

    fn push(&self, destination: usize, batch: Rc<[u8]>) {
        let slices = if self.0.is_sealed.get() {
            Vec::new()
        } else {
            self.0.aliases.borrow_mut()[destination].read(&batch)
        };

        self.0.batches.borrow_mut().push_back(PostedBatch {
            destination_index: destination,
            batch,
            slices,
        });
    }
}

impl Driver for Memory {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: duplex_core::Capabilities = duplex_core::Capabilities::DUPLEX;

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn send(&self, batch: OutboundRecord) {
        let mut counts = self.queue.0.queued_bytes.get();

        if let Some(queued_bytes) = &mut counts[1 - self.remote_index] {
            *queued_bytes += batch.as_slice().len();
        }

        self.queue.0.queued_bytes.set(counts);
        self.queue
            .push(self.remote_index, Rc::from(batch.as_slice()));
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.queue.0.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn queued_bytes(&self) -> usize {
        self.queue.0.queued_bytes.get()[1 - self.remote_index].unwrap_or_default()
    }

    fn pause(&self) {
        self.queue.set_pause(1 - self.remote_index, true);
    }

    fn resume(&self) {
        self.queue.set_pause(1 - self.remote_index, false);
    }
}
