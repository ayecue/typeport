use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::{Capabilities, Protocol, Role};
use duplex_provider::ProviderChannel;
use duplex_provider_strategy::Sender as _;
use duplex_scheduler::{Clock, LocalTask, Scheduler, Sleep};
use duplex_strategy_snapshot::{DeliveryPolicy, SnapshotOptions, SnapshotStrategy, Update};
use duplex_test_support::ManualScheduler;
use duplex_test_support::fixtures::tracking_provider::{Status, Tracker, Tracking};
use duplex_test_support::frames::{AliasTable, Frame, Slice, Version};
use duplex_transport::frame::CORE_MAJOR;
use duplex_transport::{CompletionMode, Driver, RecordCapacity, Submission, Transport};
use typecast_stream::OutboundRecord;

use super::delivery::DeliveryFixture;

type TimerHook = Box<dyn FnOnce()>;

#[derive(Clone, Default)]
pub struct TestClock {
    scheduler: ManualScheduler,
    now: Rc<Cell<Duration>>,
    timers: Rc<RefCell<Vec<Timeout>>>,
    pub inline: Rc<Cell<bool>>,
    delays: Rc<RefCell<Vec<Duration>>>,
    pub wakeups: Rc<Cell<usize>>,
    pub on_timeout: Rc<Cell<Option<TimerHook>>>,
}

struct Timeout {
    due: Duration,
    is_cancelled: Rc<Cell<bool>>,
    task: Box<dyn FnOnce()>,
}

#[derive(Default)]
pub struct Timer(Rc<Cell<bool>>);

impl Drop for Timer {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

impl TestClock {
    pub fn advance(&self, millis: u64) {
        let target = self.now() + Duration::from_millis(millis);

        loop {
            let next = {
                let mut timers = self.timers.borrow_mut();

                timers.retain(|timer| !timer.is_cancelled.get());

                timers
                    .iter()
                    .enumerate()
                    .filter(|(_, timer)| timer.due <= target)
                    .min_by_key(|(_, timer)| timer.due)
                    .map(|(index, _)| index)
                    .map(|index| timers.remove(index))
            };
            let Some(timer) = next else { break };

            self.now.set(self.now().max(timer.due));
            self.fire(timer.task);
        }

        self.now.set(target);
        self.run_tasks();
    }

    pub fn fire_stale_timer(&self) {
        let timer = self.timers.borrow_mut().remove(0);

        assert!(timer.is_cancelled.get());
        self.fire(timer.task);
    }

    fn fire(&self, task: Box<dyn FnOnce()>) {
        self.wakeups.update(|count| count + 1);
        assert!(self.wakeups.get() <= 16, "timer loop");
        task();
    }

    pub fn assert_delays(&self, millis: &[u64]) {
        assert_eq!(
            *self.delays.borrow(),
            millis
                .iter()
                .copied()
                .map(Duration::from_millis)
                .collect::<Vec<_>>()
        );
    }

    pub fn run_tasks(&self) {
        assert!((0..32).any(|_| !self.scheduler.run_task()));
    }

    pub fn elapse_without_callbacks(&self, millis: u64) {
        self.now.update(|now| now + Duration::from_millis(millis));
    }
}

impl Clock for TestClock {
    fn now(&self) -> Duration {
        self.now.get()
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        Sleep::from_scheduler(self, delay)
    }
}

impl Scheduler for TestClock {
    type Timer = Timer;

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.scheduler.defer(task);
    }

    fn schedule_timeout(&self, delay: Duration, task: Box<dyn FnOnce()>) -> Timer {
        let timer = Timer::default();

        self.delays.borrow_mut().push(delay);
        if let Some(hook) = self.on_timeout.take() {
            hook();
        }

        if self.inline.get() && delay.is_zero() {
            self.fire(task);
        } else {
            self.timers.borrow_mut().push(Timeout {
                due: self.now() + delay,
                is_cancelled: Rc::clone(&timer.0),
                task,
            });
        }

        timer
    }

    fn schedule_interval(&self, _: Duration, _: Box<dyn Fn()>) -> Timer {
        Timer::default()
    }

    fn spawn(&self, task: LocalTask) {
        self.scheduler.spawn(task);
    }
}

#[derive(Default)]
pub struct DeliveryDriver {
    pub clock: TestClock,
    pub bytes: Cell<usize>,
    pub capacity: Cell<Option<RecordCapacity>>,
    pub notifies: Cell<bool>,
    pub is_stalled: Cell<bool>,
    pub on_submit: RefCell<Option<Box<dyn FnOnce()>>>,
    pub messages: RefCell<Vec<Vec<u8>>>,
    aliases: RefCell<AliasTable>,
}

impl DeliveryDriver {
    pub fn connect(
        interval: Option<Duration>,
    ) -> (ProviderChannel<Tracker, Self>, Transport<Self>) {
        Self::connect_with_policy(interval, Update::propose)
    }

    pub fn connect_with_policy(
        interval: Option<Duration>,
        policy: DeliveryPolicy,
    ) -> (ProviderChannel<Tracker, Self>, Transport<Self>) {
        let transport = Transport::prepare(
            Self::default(),
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();
        let tracker =
            duplex_provider::Provider::new(&transport, ChannelOptions::without_health_checks())
                .listen()
                .unwrap();

        Self::open::<Tracking>(&transport);
        transport
            .register_strategy(SnapshotStrategy::with_policy(
                DeliveryFixture::LIMITS,
                policy,
            ))
            .unwrap();
        tracker
            .sender()
            .unwrap()
            .bind_delivery::<Status, SnapshotStrategy>(SnapshotOptions {
                interval,
                ..DeliveryFixture::MANUAL
            })
            .unwrap();

        (tracker, transport)
    }

    pub fn open<P: Protocol>(transport: &Transport<Self>) {
        transport.downgrade().receive(
            Slice {
                core: CORE_MAJOR,
                channel: P::CHANNEL_ID,
                sender: Role::Client as u8,
                connection: 0,
                frames: vec![Frame::Open {
                    id: 1,
                    core: Version { major: 2, minor: 0 },
                    protocol: Version { major: 1, minor: 1 },
                    fingerprint: P::VERSIONS[1].fingerprint,
                    payload: Vec::new(),
                }],
            }
            .encode(),
        );
        transport.driver().clock.run_tasks();
    }

    pub fn create_status(entity_id: u32, text: &'static str) -> Status<'static> {
        Status {
            entity_id,
            text: text.into(),
        }
    }
}

impl Driver for DeliveryDriver {
    type Scheduler = TestClock;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Tracked;

    fn start(
        &self,
        _: duplex_transport::WeakTransport<Self>,
    ) -> Result<(), duplex_transport::StartError> {
        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn scheduler(&self) -> &TestClock {
        &self.clock
    }

    fn queued_bytes(&self) -> usize {
        self.bytes.get()
    }

    fn record_capacity(&self) -> Option<RecordCapacity> {
        self.capacity.get()
    }

    fn notifies_capacity(&self) -> bool {
        self.notifies.get()
    }

    fn is_writable(&self) -> bool {
        !self.is_stalled.get()
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn submit(&self, batch: OutboundRecord, _sequence: u64) -> Submission {
        for slice in self.aliases.borrow_mut().read(batch.as_slice()) {
            for frame in slice.frames {
                if let Frame::Message { body, .. } = frame {
                    self.messages.borrow_mut().push(body);
                }
            }
        }

        if let Some(callback) = self.on_submit.take() {
            callback();
        }

        Submission::Complete
    }
}
