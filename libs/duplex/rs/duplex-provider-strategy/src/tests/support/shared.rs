use std::any::TypeId;
use std::cell::RefCell;

use duplex_core::{
    Capabilities, ClientSide, Message, MessageRequirementTable, NoResponse, NotificationMessage,
    Peer, Protocol, ProviderSide, SecurityLevel, SnapshotMessage, Version,
};
use duplex_strategy::{
    BindingId, DeliveryError, DeliveryStatus, FrameId, FrameStorage, Selection, Strategy,
};

use crate::{Delivery, Sender, Session};

static REQ_FIRST: MessageRequirementTable = MessageRequirementTable {
    limit: 64,
    ..MessageRequirementTable::NONE
};
static REQ_SECOND: MessageRequirementTable = MessageRequirementTable {
    limit: 128,
    ..MessageRequirementTable::NONE
};
static REQ_MISMATCH: MessageRequirementTable = MessageRequirementTable {
    limit: 65,
    ..MessageRequirementTable::NONE
};

pub struct TestProtocol;

impl Protocol for TestProtocol {
    type Ack = ();
    type Open = ();
    type Refusal = ();

    const CHANNEL: &'static str = "strategy-test";
    const CHANNEL_ID: u32 = 1;
    const FLAVOURS: &'static [duplex_core::TransportFlavour] = &[];
    const HANDSHAKE: bool = false;
    const REQUIRES: Capabilities = Capabilities::NONE;
    const SECURITY: SecurityLevel = SecurityLevel::None;
    const SIGNED: bool = false;
    const VERSION: Version = Version { major: 2, minor: 3 };
    const VERSIONS: &'static [duplex_core::VersionInfo] = &[];
}

pub struct ProviderPeer;

impl Peer for ProviderPeer {
    type Protocol = TestProtocol;
    type Remote = RemotePeer;
    type Side = ProviderSide;

    const SEND_REQUIREMENTS: &'static [&'static MessageRequirementTable] = &[
        <FirstMessage as Message>::REQUIREMENTS,
        <SecondMessage as Message>::REQUIREMENTS,
    ];
}

pub struct RemotePeer;

impl Peer for RemotePeer {
    type Protocol = TestProtocol;
    type Remote = ProviderPeer;
    type Side = ClientSide;
}

pub struct FirstMessage;

impl Message for FirstMessage {
    type Exchange = NoResponse;
    type Sender = ProviderPeer;

    const ID: u32 = 0;
    const REQUIREMENTS: &'static MessageRequirementTable = &REQ_FIRST;
    const SINCE: u16 = 1;
}

impl NotificationMessage for FirstMessage {
    type Ref<'a> = Self;
}

impl SnapshotMessage for FirstMessage {
    fn snapshot_key(&self) -> u32 {
        10
    }
}

pub struct SecondMessage;

impl Message for SecondMessage {
    type Exchange = NoResponse;
    type Sender = ProviderPeer;

    const ID: u32 = 1;
    const REQUIREMENTS: &'static MessageRequirementTable = &REQ_SECOND;
    const SINCE: u16 = 3;
}

impl NotificationMessage for SecondMessage {
    type Ref<'a> = Self;
}

impl SnapshotMessage for SecondMessage {
    fn snapshot_key(&self) -> u32 {
        11
    }
}

pub struct FutureMessage;

impl Message for FutureMessage {
    type Exchange = NoResponse;
    type Sender = ProviderPeer;

    const ID: u32 = 2;
    const REQUIREMENTS: &'static MessageRequirementTable = &REQ_SECOND;
    const SINCE: u16 = 4;
}

impl NotificationMessage for FutureMessage {
    type Ref<'a> = Self;
}

impl SnapshotMessage for FutureMessage {
    fn snapshot_key(&self) -> u32 {
        12
    }
}

pub struct MismatchedLimit;

impl Message for MismatchedLimit {
    type Exchange = NoResponse;
    type Sender = ProviderPeer;

    const ID: u32 = 0;
    const REQUIREMENTS: &'static MessageRequirementTable = &REQ_MISMATCH;
    const SINCE: u16 = 1;
}

impl NotificationMessage for MismatchedLimit {
    type Ref<'a> = Self;
}

impl SnapshotMessage for MismatchedLimit {
    fn snapshot_key(&self) -> u32 {
        13
    }
}

pub struct OutOfBoundsMessage;

impl Message for OutOfBoundsMessage {
    type Exchange = NoResponse;
    type Sender = ProviderPeer;

    const ID: u32 = 2;
    const REQUIREMENTS: &'static MessageRequirementTable = &REQ_SECOND;
    const SINCE: u16 = 1;
}

impl NotificationMessage for OutOfBoundsMessage {
    type Ref<'a> = Self;
}

impl SnapshotMessage for OutOfBoundsMessage {
    fn snapshot_key(&self) -> u32 {
        14
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestError {
    Delivery(DeliveryError),
    Sender,
}

impl From<DeliveryError> for TestError {
    fn from(error: DeliveryError) -> Self {
        Self::Delivery(error)
    }
}

pub struct TestStrategy;

impl duplex_strategy::Delivery for TestStrategy {
    fn submit(
        &mut self,
        _submission: duplex_strategy::DeliverySubmission,
        _storage: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        Ok(())
    }

    fn is_ready(&self) -> bool {
        true
    }

    fn flush(&mut self, _binding: BindingId) {}

    fn invalidate(&mut self, _binding: BindingId, _key: u32) -> Option<FrameId> {
        None
    }

    fn select(&mut self, _include: &mut dyn FnMut(FrameId) -> Selection) {}

    fn release(&mut self, _binding: BindingId) {}
}

impl Strategy for TestStrategy {
    type Options = u32;
    type Stats = ();

    fn bind(
        &mut self,
        _binding: BindingId,
        _options: Self::Options,
    ) -> Result<usize, DeliveryError> {
        Ok(0)
    }

    fn stats(&self) -> Self::Stats {}
}

#[derive(Clone)]
pub struct TestSender {
    session: RefCell<Result<Session<ProviderPeer>, TestError>>,
    bind_result: RefCell<Result<(), TestError>>,
    bind_types: RefCell<Vec<TypeId>>,
}

impl TestSender {
    pub fn create(session: Session<ProviderPeer>) -> Self {
        Self {
            session: RefCell::new(Ok(session)),
            bind_result: RefCell::new(Ok(())),
            bind_types: RefCell::new(Vec::new()),
        }
    }

    pub fn set_session_result(&self, result: Result<Session<ProviderPeer>, TestError>) {
        *self.session.borrow_mut() = result;
    }

    pub fn set_bind_result(&self, result: Result<(), TestError>) {
        *self.bind_result.borrow_mut() = result;
    }

    pub fn bind_types(&self) -> Vec<TypeId> {
        self.bind_types.borrow().clone()
    }
}

impl Sender for TestSender {
    type Error = TestError;
    type Peer = ProviderPeer;

    fn session(&self) -> Result<Session<Self::Peer>, Self::Error> {
        *self.session.borrow()
    }

    fn register_strategy<S: Strategy>(&self, _strategy: S) -> Result<(), Self::Error> {
        Ok(())
    }

    fn flush_delivery(&self) -> Result<(), Self::Error> {
        Ok(())
    }
}

impl<M> Delivery<M> for TestSender
where
    M: SnapshotMessage<Sender = ProviderPeer>,
{
    fn bind<S: Strategy>(&self, _options: S::Options) -> Result<(), Self::Error> {
        self.bind_types.borrow_mut().push(TypeId::of::<S>());

        *self.bind_result.borrow()
    }

    fn submit(&self, _value: &M) -> Result<DeliveryStatus, Self::Error> {
        Ok(DeliveryStatus::Stored)
    }

    fn invalidate(&self, _key: u32) -> Result<bool, Self::Error> {
        Ok(true)
    }
}
