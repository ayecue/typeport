use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::rc::Rc;
use std::sync::Arc;
use std::task::Wake;

use duplex_channel::{ChannelOptions, IncomingStream};
use duplex_client::ClientChannel;
use duplex_core::{Capabilities, ErrorCode, Protocol, Role};
use duplex_provider::ProviderChannel;
use duplex_strategy::{
    BindingId, Delivery, DeliveryError, DeliverySubmission, FrameId, FrameStorage, Selection,
    Strategy,
};
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{
    Add, Calculation, Calculator, Count, Log, LogRef, Phase,
};
use duplex_test_support::fixtures::calculator_v2_provider;
use duplex_test_support::fixtures::migration::{CalculationMigration1, Upgrade};
use duplex_test_support::fixtures::tracking_provider::Tracking;
use duplex_test_support::frames::{AliasTable, Frame, Slice, Version};
use duplex_test_support::{ManualScheduler, Memory, MemoryQueue};
use duplex_transport::{CompletionMode, Driver, Submission, Transport, WeakTransport};
use typecast_binary::{Binary, BinaryReader, BinaryWriter, Error as BinaryError};
use typecast_core::{BorrowDecode, Codec, Decode, Encode, ValidatedDecode};
use typecast_stream::OutboundRecord;
use typedef_core::Validation;

pub const MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;

type RandomHook = Box<dyn FnMut(&LifecycleDriver) -> [u8; 16]>;
type SubmitHook = Box<dyn FnMut(&LifecycleDriver, &[Slice]) -> Submission>;

pub struct LifecycleDriver {
    clock: ManualScheduler,
    transport: std::cell::OnceCell<WeakTransport<Self>>,
    sequence: Cell<u64>,
    pressure: Cell<usize>,
    checks_before_stall: Cell<Option<usize>>,
    writable: Cell<bool>,
    reads_paused: Cell<bool>,
    random_calls: Cell<usize>,
    aliases: RefCell<AliasTable>,
    events: Rc<RefCell<Vec<String>>>,
    frames: Rc<RefCell<Vec<(u32, Frame)>>>,
    on_random: RefCell<Option<RandomHook>>,
    on_submit: RefCell<Option<SubmitHook>>,
    on_capacity: RefCell<Option<Box<dyn FnOnce()>>>,
    on_schedule: RefCell<Option<Box<dyn FnOnce()>>>,
    on_resume: RefCell<Option<Box<dyn FnOnce()>>>,
    on_end: RefCell<Option<Box<dyn FnOnce()>>>,
    end_calls: Cell<usize>,
}

impl LifecycleDriver {
    pub fn create_transport(
        events: Rc<RefCell<Vec<String>>>,
        frames: Rc<RefCell<Vec<(u32, Frame)>>>,
    ) -> (Transport<Self>, ManualScheduler) {
        Self::create_with_options(
            events,
            frames,
            duplex_transport::TransportOptions::default(),
        )
    }

    pub fn create_with_options(
        events: Rc<RefCell<Vec<String>>>,
        frames: Rc<RefCell<Vec<(u32, Frame)>>>,
        options: duplex_transport::TransportOptions,
    ) -> (Transport<Self>, ManualScheduler) {
        let clock = ManualScheduler::default();
        let driver = Self {
            clock: clock.clone(),
            transport: std::cell::OnceCell::new(),
            sequence: Cell::default(),
            pressure: Cell::new(0),
            checks_before_stall: Cell::default(),
            writable: Cell::new(true),
            reads_paused: Cell::default(),
            random_calls: Cell::new(0),
            aliases: RefCell::default(),
            events,
            frames,
            on_random: RefCell::default(),
            on_submit: RefCell::default(),
            on_capacity: RefCell::default(),
            on_schedule: RefCell::default(),
            on_resume: RefCell::default(),
            on_end: RefCell::default(),
            end_calls: Cell::new(0),
        };
        let transport = Transport::prepare(driver, options).start().unwrap();

        (transport, clock)
    }

    pub fn transport(&self) -> WeakTransport<Self> {
        self.transport.get().unwrap().clone()
    }

    pub fn sequence(&self) -> u64 {
        self.sequence.get()
    }

    pub fn set_pressure(&self, bytes: usize) {
        self.checks_before_stall.set(None);
        self.pressure.set(bytes);
    }

    pub fn stall_after_checks(&self, count: usize) {
        self.checks_before_stall.set(Some(count));
    }

    pub fn is_full(&self) -> bool {
        self.pressure.get() == MAX_BUFFERED_BYTES
    }

    pub fn reads_paused(&self) -> bool {
        self.reads_paused.get()
    }

    pub fn message_bodies(&self) -> Vec<Vec<u8>> {
        self.frames
            .borrow()
            .iter()
            .filter_map(|(_, frame)| match frame {
                Frame::Message { body, .. } => Some(body.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn on_schedule(&self, hook: impl FnOnce() + 'static) {
        self.on_schedule.replace(Some(Box::new(hook)));
    }

    pub fn on_capacity(&self, hook: impl FnOnce() + 'static) {
        self.on_capacity.replace(Some(Box::new(hook)));
    }

    pub fn on_resume(&self, hook: impl FnOnce() + 'static) {
        self.on_resume.replace(Some(Box::new(hook)));
    }

    pub fn set_end_hook(&self, hook: impl FnOnce() + 'static) {
        self.on_end.replace(Some(Box::new(hook)));
    }

    pub fn end_calls(&self) -> usize {
        self.end_calls.get()
    }

    pub fn set_writable(&self, writable: bool) {
        self.writable.set(writable);
    }

    pub fn random_calls(&self) -> usize {
        self.random_calls.get()
    }

    pub fn set_random_hook(&self, hook: impl FnMut(&Self) -> [u8; 16] + 'static) {
        self.on_random.replace(Some(Box::new(hook)));
    }

    pub fn set_submit_hook(&self, hook: impl FnMut(&Self, &[Slice]) -> Submission + 'static) {
        self.on_submit.replace(Some(Box::new(hook)));
    }

    pub fn receive_calculator(&self, connection: u32, frame: Frame) {
        self.receive_slice(
            Calculation::CHANNEL_ID,
            Role::Client,
            connection,
            vec![frame],
        );
    }

    pub fn receive_tracking(&self, connection: u32, frame: Frame) {
        self.receive_slice(Tracking::CHANNEL_ID, Role::Client, connection, vec![frame]);
    }

    pub fn open_calculator(&self, id: u32) {
        self.receive_calculator(
            0,
            Frame::Open {
                id,
                core: Version { major: 2, minor: 0 },
                protocol: Version { major: 1, minor: 1 },
                fingerprint: Calculation::VERSIONS[1].fingerprint,
                payload: Vec::new(),
            },
        );
    }

    pub fn acknowledge_calculator(&self, minor: u16) {
        let id = self
            .frames
            .borrow()
            .iter()
            .find_map(|(_, frame)| match frame {
                Frame::Open { id, .. } => Some(*id),
                _ => None,
            })
            .expect("client sent Open");

        self.receive_slice(
            Calculation::CHANNEL_ID,
            Role::Provider,
            0,
            vec![Frame::Ack {
                id,
                connection: 1,
                core: Version { major: 2, minor: 0 },
                protocol: Version {
                    major: Calculation::VERSION.major,
                    minor,
                },
                fingerprint: Calculation::VERSIONS[usize::from(minor)].fingerprint,
                deprecation: None,
                payload: Vec::new(),
            }],
        );
    }

    pub fn open_tracking(&self, id: u32) {
        self.receive_tracking(
            0,
            Frame::Open {
                id,
                core: Version { major: 2, minor: 0 },
                protocol: Version { major: 1, minor: 1 },
                fingerprint: Tracking::VERSIONS[1].fingerprint,
                payload: Vec::new(),
            },
        );
    }

    pub fn receive_slice(&self, channel: u32, sender: Role, connection: u32, frames: Vec<Frame>) {
        self.transport().receive(
            Slice {
                core: duplex_test_support::frames::CORE,
                channel,
                sender: sender as u8,
                connection,
                frames,
            }
            .encode(),
        );
    }

    pub fn record_event(&self, event: impl Into<String>) {
        self.events.borrow_mut().push(event.into());
    }

    pub fn drain_tasks(clock: &ManualScheduler) {
        while clock.run_task() {}
    }

    pub fn format_frame(frame: &Frame) -> String {
        match frame {
            Frame::Listen => "Listen".to_owned(),
            Frame::Ping => "Ping".to_owned(),
            Frame::Pong => "Pong".to_owned(),
            Frame::Ack { id, connection, .. } => format!("Ack:{id}:{connection}"),
            Frame::Refuse { id, reason, .. } => format!("Refuse:{id}:{reason}"),
            Frame::Close { reason } => format!("Close:{reason}"),
            Frame::Message { body, .. } => format!("Message:{}", body.len()),
            Frame::Fragment { bytes, .. } => format!("Fragment:{}", bytes.len()),
            other => format!("{other:?}"),
        }
    }
}

impl Driver for LifecycleDriver {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Tracked;
    const REPORTS_WRITE_FAILURES: bool = true;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), duplex_transport::StartError> {
        assert!(self.transport.set(receiver).is_ok());

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn scheduler(&self) -> &ManualScheduler {
        if let Some(hook) = self.on_schedule.take() {
            hook();
        }

        &self.clock
    }

    fn is_writable(&self) -> bool {
        self.writable.get()
    }

    fn queued_bytes(&self) -> usize {
        if let Some(hook) = self.on_capacity.take() {
            hook();
        }

        if let Some(count) = self.checks_before_stall.get() {
            if count == 0 {
                self.set_pressure(MAX_BUFFERED_BYTES);
            } else {
                self.checks_before_stall.set(Some(count - 1));
            }
        }

        self.pressure.get()
    }

    fn random_bytes(&self) -> [u8; 16] {
        self.random_calls.update(|count| count + 1);

        let hook = self.on_random.borrow_mut().take();

        if let Some(mut hook) = hook {
            let bytes = hook(self);

            if self.on_random.borrow().is_none() {
                self.on_random.replace(Some(hook));
            }

            return bytes;
        }

        [0; 16]
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        self.sequence.set(sequence);

        let slices = self.aliases.borrow_mut().read(batch.as_slice());

        for slice in &slices {
            for frame in &slice.frames {
                self.events.borrow_mut().push(Self::format_frame(frame));
                self.frames
                    .borrow_mut()
                    .push((slice.connection, frame.clone()));
            }
        }

        let hook = self.on_submit.borrow_mut().take();

        if let Some(mut hook) = hook {
            let result = hook(self, &slices);

            if self.on_submit.borrow().is_none() {
                self.on_submit.replace(Some(hook));
            }

            return result;
        }

        Submission::Complete
    }

    fn pause(&self) {
        self.reads_paused.set(true);
    }

    fn resume(&self) {
        self.reads_paused.set(false);
        if let Some(hook) = self.on_resume.take() {
            hook();
        }
    }

    fn handle_end(&self) {
        self.end_calls.update(|count| count + 1);
        if let Some(hook) = self.on_end.take() {
            hook();
        }
    }
}

thread_local! {
    static DECODE_HOOK: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::default();
    static ENCODE_HOOK: RefCell<Option<Box<dyn FnMut()>>> = RefCell::default();
}

pub struct ReentrantCodec;

impl ReentrantCodec {
    pub fn with_decode_hook(hook: impl FnOnce() + 'static) {
        DECODE_HOOK.with(|slot| slot.replace(Some(Box::new(hook))));
    }

    pub fn with_encode_hook(hook: impl FnMut() + 'static) {
        ENCODE_HOOK.with(|slot| slot.replace(Some(Box::new(hook))));
    }

    pub fn clear_encode_hook() {
        ENCODE_HOOK.with(|slot| {
            slot.take();
        });
    }

    fn run_encode_hook() {
        let hook = ENCODE_HOOK.with(|slot| slot.borrow_mut().take());

        if let Some(mut hook) = hook {
            hook();
        }
    }

    pub fn create_pair() -> (
        ClientChannel<User, Memory, Self>,
        ProviderChannel<Calculator, Memory, Self>,
        MemoryQueue,
    ) {
        let (user, calculator, queue) = Memory::create_transports();

        (
            duplex_client::Client::new(&user, ChannelOptions::default())
                .connect()
                .unwrap(),
            duplex_provider::Provider::new(&calculator, ChannelOptions::default())
                .listen()
                .unwrap(),
            queue,
        )
    }
}

impl Codec for ReentrantCodec {
    type Error = BinaryError;
    type Reader<'de> = BinaryReader<'de>;
    type Writer = BinaryWriter;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> BinaryWriter {
        Binary::create_writer(bytes, minor)
    }

    fn into_bytes(writer: BinaryWriter) -> Vec<u8> {
        Binary::into_bytes(writer)
    }

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> BinaryReader<'_> {
        Binary::create_reader(bytes, minor, validates)
    }

    fn verify_end(reader: &BinaryReader<'_>) -> Result<(), BinaryError> {
        if let Some(hook) = DECODE_HOOK.with(RefCell::take) {
            hook();
        }

        Binary::verify_end(reader)
    }
}

macro_rules! reentrant_codec {
    ($($ty:ty),*) => {
        $(
            impl Encode<ReentrantCodec> for $ty {
                fn encode(&self, writer: &mut BinaryWriter) -> Result<(), BinaryError> {
                    ReentrantCodec::run_encode_hook();
                    <Self as Encode<Binary>>::encode(self, writer)
                }
            }

            impl Decode<ReentrantCodec> for $ty {
                fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, BinaryError> {
                    <Self as Decode<Binary>>::decode(reader)
                }
            }

            impl ValidatedDecode<ReentrantCodec> for $ty {
                fn decode_with_validation(
                    reader: &mut BinaryReader<'_>,
                    validation: &Validation,
                ) -> Result<Self, BinaryError> {
                    <Self as ValidatedDecode<Binary>>::decode_with_validation(reader, validation)
                }
            }
        )*
    };
}

reentrant_codec!(
    Add,
    Count,
    Phase,
    Log<'static>,
    calculator_client::Add,
    calculator_client::Log<'static>,
    calculator_client::Sum,
    i64,
    u32,
    u64,
    (),
    Infallible
);

impl<'de> BorrowDecode<'de, ReentrantCodec> for LogRef<'de> {
    fn decode_ref(reader: &mut BinaryReader<'de>) -> Result<Self, BinaryError> {
        <Self as BorrowDecode<'de, Binary>>::decode_ref(reader)
    }

    fn decode_ref_with_validation(
        reader: &mut BinaryReader<'de>,
        validation: &Validation,
    ) -> Result<Self, BinaryError> {
        <Self as BorrowDecode<'de, Binary>>::decode_ref_with_validation(reader, validation)
    }
}

pub struct CallbackWaker {
    on_wake: Box<dyn Fn() + Send + Sync>,
}

impl CallbackWaker {
    pub fn create(on_wake: impl Fn() + Send + Sync + 'static) -> std::task::Waker {
        std::task::Waker::from(Arc::new(Self {
            on_wake: Box::new(on_wake),
        }))
    }
}

impl Wake for CallbackWaker {
    fn wake(self: Arc<Self>) {
        (self.on_wake)();
    }
}

pub struct DropInputOnItemMigration {
    input: Rc<RefCell<Option<IncomingStream<(), i64>>>>,
    did_migrate: Rc<Cell<bool>>,
}

impl DropInputOnItemMigration {
    pub fn new(
        input: Rc<RefCell<Option<IncomingStream<(), i64>>>>,
        did_migrate: Rc<Cell<bool>>,
    ) -> Self {
        Self { input, did_migrate }
    }
}

impl CalculationMigration1 for DropInputOnItemMigration {
    fn migrate_add(&self, message: Add) -> Result<calculator_v2_provider::Add<'static>, ErrorCode> {
        Upgrade.migrate_add(message)
    }

    fn migrate_sum_message_item(&self, _value: i64) -> Result<i64, ErrorCode> {
        self.did_migrate.set(true);
        self.input.borrow_mut().take();

        Err(ErrorCode::MalformedMessage)
    }
}

pub struct ReleaseHookStrategy {
    on_release: Option<Box<dyn FnOnce()>>,
}

impl ReleaseHookStrategy {
    pub fn new(on_release: impl FnOnce() + 'static) -> Self {
        Self {
            on_release: Some(Box::new(on_release)),
        }
    }
}

impl Strategy for ReleaseHookStrategy {
    type Options = ();
    type Stats = ();

    fn bind(&mut self, _: BindingId, (): ()) -> Result<usize, DeliveryError> {
        Ok(64)
    }

    fn stats(&self) {}
}

impl Delivery for ReleaseHookStrategy {
    fn submit(
        &mut self,
        _: DeliverySubmission,
        _: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        Ok(())
    }

    fn is_ready(&self) -> bool {
        false
    }

    fn flush(&mut self, _: BindingId) {}

    fn invalidate(&mut self, _: BindingId, _: u32) -> Option<FrameId> {
        None
    }

    fn select(&mut self, _: &mut dyn FnMut(FrameId) -> Selection) {}

    fn release(&mut self, _: BindingId) {
        if let Some(hook) = self.on_release.take() {
            hook();
        }
    }
}
