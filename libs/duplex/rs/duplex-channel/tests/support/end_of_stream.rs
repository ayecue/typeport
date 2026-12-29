use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{ErrorCode, Message, Protocol, Role};
use duplex_metrics_transport::TransportMetricsExt;
use duplex_test_support::ManualScheduler;
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::{Add, Calculation as Calculator, Log};
use duplex_test_support::fixtures::tracking_provider::{Echo, Event};
use duplex_test_support::frames::Frame;
use duplex_transport::{Transport, TransportOptions};

use super::CalculatorFixture;
use super::lifecycle::LifecycleDriver;
use super::teardown::{Calculation, TeardownFixture, Tracking};

pub struct EndOfStreamFixture {
    pub transport: Transport<LifecycleDriver>,
    pub clock: ManualScheduler,
    pub calculator: Calculation,
    pub tracker: Tracking,
    /// Logs and session ends of the calculator, and the end of the driver.
    pub events: Rc<RefCell<Vec<String>>>,
}

impl EndOfStreamFixture {
    pub fn create(options: TransportOptions) -> Self {
        let (transport, clock, calculator, tracker) = TeardownFixture::create_sessions(options);
        let events = Rc::new(RefCell::new(Vec::new()));

        calculator.subscribe::<Log>({
            let events = Rc::clone(&events);

            move |log, _| events.borrow_mut().push(log.text.to_owned())
        });
        calculator.subscribe_close({
            let events = Rc::clone(&events);

            move |end| events.borrow_mut().push(format!("{:?}", end.reason()))
        });
        transport.driver().set_end_hook({
            let events = Rc::clone(&events);

            move || events.borrow_mut().push("driver".to_owned())
        });

        Self {
            transport,
            clock,
            calculator,
            tracker,
            events,
        }
    }

    /// Starts a tracker notification that blocks every later delivery.
    pub fn receive_fragment(&self) {
        self.receive_tracker(Self::create_fragment(&Frame::Message {
            type_id: Event::ID,
            id: None,
            body: BinaryCodec::encode_bytes(&Event {
                text: "incomplete".into(),
            }),
        }));
    }

    pub fn receive_log_fragment(&self) {
        self.receive_calculator(vec![Self::create_fragment(&Self::create_log())]);
    }

    fn create_fragment(frame: &Frame) -> Frame {
        Frame::Fragment {
            is_last: false,
            bytes: frame.to_bytes()[..3].to_vec(),
        }
    }

    fn create_log() -> Frame {
        Frame::Message {
            type_id: Log::ID,
            id: None,
            body: BinaryCodec::encode_bytes(&CalculatorFixture::create_log("log")),
        }
    }

    pub fn receive_log_and_close(&self) {
        self.receive_calculator(vec![
            Self::create_log(),
            Frame::Close {
                reason: ErrorCode::Denial.into(),
            },
        ]);
    }

    pub fn receive_add(&self) {
        self.receive_calculator(vec![Frame::Message {
            type_id: Add::ID,
            id: Some(0),
            body: BinaryCodec::encode_bytes(&Add { a: 1, b: 2 }),
        }]);
    }

    pub fn receive_echo(&self) {
        self.receive_tracker(Frame::Message {
            type_id: Echo::ID,
            id: Some(0),
            body: BinaryCodec::encode_bytes(&Echo { value: 1 }),
        });
    }

    fn receive_tracker(&self, frame: Frame) {
        self.transport
            .driver()
            .receive_tracking(self.tracker.connection().unwrap().value(), frame);
    }

    fn receive_calculator(&self, frames: Vec<Frame>) {
        self.transport.driver().receive_slice(
            Calculator::CHANNEL_ID,
            Role::Client,
            self.calculator.connection().unwrap().value(),
            frames,
        );
    }

    pub fn assert_ending(&self) {
        if let Some(reader) = self.transport.metrics() {
            let sample = reader.read();

            assert_eq!(
                sample.state,
                duplex_metrics_transport::SampleState::EndTransition
            );
            assert_eq!(sample.end_details, self.transport.end_details());
        }

        let _ = self;
    }
}
