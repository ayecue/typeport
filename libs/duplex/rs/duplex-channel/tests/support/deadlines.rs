use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::{ChannelOptions, ItemWriter};
use duplex_core::{ErrorCode, Message as _};
use duplex_metrics_channel::ChannelMetricsOptions as _;
use duplex_provider::{Provider, ProviderChannel};
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Count, Phase};
use duplex_test_support::frames::Frame;
use duplex_test_support::{ManualScheduler, Recorder};
use duplex_transport::Transport;

use super::lifecycle::LifecycleDriver;

pub struct DeadlineFixture {
    pub transport: Transport<LifecycleDriver>,
    pub calculator: ProviderChannel<Calculator, LifecycleDriver>,
    clock: ManualScheduler,
    frames: Rc<RefCell<Vec<(u32, Frame)>>>,
}

impl DeadlineFixture {
    pub fn new() -> Self {
        let frames = Rc::default();
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
        let calculator = Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks().with_metrics(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        transport.driver().open_calculator(1);

        Self {
            transport,
            calculator,
            clock,
            frames,
        }
    }

    pub fn start_count(&self, id: u32) -> ItemWriter<u64, u32> {
        let (responders, record) = Recorder::create();

        self.calculator
            .handle(move |_: Count, responder, _| record(responder));
        self.receive(Frame::Message {
            type_id: Count::ID,
            id: Some(id),
            body: BinaryCodec::encode_bytes(&Count { to: 3 }),
        });

        let writer = responders.borrow_mut().pop().unwrap().start(Phase::Active);

        LifecycleDriver::drain_tasks(&self.clock);

        writer
    }

    pub fn receive(&self, frame: Frame) {
        self.transport.driver().receive_calculator(1, frame);
        LifecycleDriver::drain_tasks(&self.clock);
    }

    pub fn advance(&self, millis: u64) {
        self.clock.advance(Duration::from_millis(millis));
        LifecycleDriver::drain_tasks(&self.clock);
    }

    pub fn count_timeouts(&self, request: u32) -> usize {
        self.count_failures(request, ErrorCode::Timeout)
    }

    pub fn count_failures(&self, request: u32, reason: ErrorCode) -> usize {
        self.frames
            .borrow()
            .iter()
            .filter(|(_, frame)| {
                matches!(frame, Frame::Failure { id, code, .. } if *id == request && *code == u32::from(reason))
            })
            .count()
    }

    pub fn receive_on_schedule(&self, frame: Frame) {
        let transport = self.transport.clone();

        self.transport.driver().on_schedule(move || {
            transport.driver().receive_calculator(1, frame);
        });
    }
}
