use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Message, Protocol, Role};
use duplex_provider::Provider;
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::{Calculation, Calculator, Log};
use duplex_test_support::fixtures::tracking_provider::{Event, Tracker, Tracking};
use duplex_test_support::frames::{Frame, Slice, Version};
use duplex_transport::Transport;
use tokio::io::{AsyncWriteExt, DuplexStream};
use typecast_binary::LengthEnvelope;
use typecast_stream::{OutboundRecord, RecordStream};

const PEER_BYTES: usize = 1024 * 1024;
const OUTPUT_BYTES: usize = 1024;

pub const DEADLINE: Duration = Duration::from_secs(5);

/// Two providers on one stream, whose peer writes its records by hand.
pub struct PeerCloseFixture {
    pub transport: Transport<StreamDriver<ProviderStream>>,
    pub calculator: duplex_provider::ProviderChannel<Calculator, StreamDriver<ProviderStream>>,
    pub tracker: duplex_provider::ProviderChannel<Tracker, StreamDriver<ProviderStream>>,
    pub peer: DuplexStream,
    pub output: Rc<Cell<Option<DuplexStream>>>,
    pub events: Rc<RefCell<Vec<String>>>,
}

impl PeerCloseFixture {
    pub async fn connect() -> Self {
        let (reader, peer) = tokio::io::duplex(PEER_BYTES);
        let (writer, output) = tokio::io::duplex(OUTPUT_BYTES);
        let owner = ProviderStream::prepare(reader, writer, StreamOptions::default());
        let options = ChannelOptions::without_health_checks();
        let calculator = Provider::<Calculator, _>::new(owner.transport(), options.clone())
            .listen()
            .unwrap();
        let tracker = Provider::<Tracker, _>::new(owner.transport(), options)
            .listen()
            .unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut fixture = Self {
            transport: owner.start().unwrap(),
            calculator,
            tracker,
            peer,
            output: Rc::new(Cell::new(Some(output))),
            events,
        };

        fixture.record_events();
        fixture
            .send(
                Calculation::CHANNEL_ID,
                0,
                vec![Self::create_open(Calculation::VERSIONS[1].fingerprint)],
            )
            .await;
        fixture
            .send(
                Tracking::CHANNEL_ID,
                0,
                vec![Self::create_open(Tracking::VERSIONS[1].fingerprint)],
            )
            .await;
        tokio::time::timeout(DEADLINE, async {
            while fixture.calculator.connection().is_none()
                || fixture.tracker.connection().is_none()
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("both channels connect");

        fixture
    }

    fn record_events(&self) {
        let events = Rc::clone(&self.events);

        self.calculator.subscribe::<Log>(move |log, next| {
            events.borrow_mut().push(log.text.to_owned());
            next.call(log);
        });

        let events = Rc::clone(&self.events);

        self.calculator
            .subscribe_close(move |end| events.borrow_mut().push(format!("{:?}", end.reason())));
    }

    fn create_open(fingerprint: u32) -> Frame {
        Frame::Open {
            id: 7,
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            fingerprint,
            payload: Vec::new(),
        }
    }

    pub fn create_log(text: impl Into<String>) -> Frame {
        Frame::Message {
            type_id: Log::ID,
            id: None,
            body: BinaryCodec::encode_bytes(&Log {
                text: text.into().into(),
            }),
        }
    }

    pub fn create_logs(count: usize) -> Vec<Frame> {
        (0..count)
            .map(|index| Self::create_log(index.to_string()))
            .collect()
    }

    pub fn create_close() -> Frame {
        Frame::Close {
            reason: ErrorCode::Denial.into(),
        }
    }

    pub fn encode_record(channel: u32, connection: u32, frames: Vec<Frame>) -> Vec<u8> {
        let slice = Slice {
            core: 1,
            channel,
            sender: Role::Client as u8,
            connection,
            frames,
        };
        let mut record = OutboundRecord::from(slice.encode());

        RecordStream::<LengthEnvelope>::enclose(&mut record);

        record.as_slice().to_vec()
    }

    async fn send(&mut self, channel: u32, connection: u32, frames: Vec<Frame>) {
        self.peer
            .write_all(&Self::encode_record(channel, connection, frames))
            .await
            .unwrap();
    }

    pub async fn send_calculator(&mut self, frames: Vec<Frame>) {
        let connection = self.calculator.connection().unwrap().value();

        self.send(Calculation::CHANNEL_ID, connection, frames).await;
    }

    /// Starts a notification that never completes and blocks every later delivery of the transport.
    pub async fn send_tracker_fragment(&mut self) {
        let connection = self.tracker.connection().unwrap().value();
        let event = Frame::Message {
            type_id: Event::ID,
            id: None,
            body: BinaryCodec::encode_bytes(&Event {
                text: "incomplete".into(),
            }),
        }
        .to_bytes();

        self.send(
            Tracking::CHANNEL_ID,
            connection,
            vec![Frame::Fragment {
                is_last: false,
                bytes: event[..3].to_vec(),
            }],
        )
        .await;
    }

    pub async fn send_partial_record(&mut self) {
        let record = Self::encode_record(Calculation::CHANNEL_ID, 1, vec![Self::create_log("cut")]);

        self.peer
            .write_all(&record[..record.len() - 1])
            .await
            .unwrap();
    }

    pub async fn wait_for_disconnect(&self) {
        tokio::time::timeout(DEADLINE, self.transport.driver().await_disconnect())
            .await
            .expect("the disconnect is signalled");
    }
}
