#![allow(dead_code)]

pub mod binary;
pub mod codec;
pub mod cs;
pub mod dispatch;
pub mod fragments;
pub mod handshake;
pub mod hub;
pub mod panic;
pub mod scenarios;
pub mod security;
pub mod streams;
pub mod tags;
pub mod ts;
pub mod validation;
pub mod versions;

use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{Channel, Health, Message as _, NextNotification, Protocol, Responder, Role};
use duplex_test_support::binary::encode_bytes;
use duplex_test_support::fixtures::calculator_client::{Add, Log};
use duplex_test_support::fixtures::calculator_provider as provider;
use duplex_test_support::fixtures::calculator_provider::{
    Calculation, Calculator, CalculatorRouter, LogRef, Progress,
};
use duplex_test_support::frames::{self, Frame, Slice};
use duplex_test_support::{Memory, MemoryQueue, create_recorder};

pub const CONNECTION: u32 = 1;
pub const CHANNEL: u32 = <Calculation as Protocol>::CHANNEL_ID;

pub fn create_batch(from: Role, connection: u32, frames: Vec<Frame>) -> Slice {
    Slice {
        core: frames::CORE,
        channel: CHANNEL,
        sender: from as u8,
        connection,
        frames,
    }
}

pub fn create_log(text: &str) -> Log<'static> {
    Log {
        text: text.to_owned().into(),
    }
}

pub fn add_request(id: u32, a: i64, b: i64) -> Frame {
    Frame::Message {
        type_id: 1,
        id: Some(id),
        body: encode_bytes(&Add { a, b }),
    }
}

pub fn create_health_recorder<P: duplex_core::Peer>(
    channel: &Channel<P, Memory>,
) -> Rc<RefCell<Vec<Health>>> {
    let (healths, record) = create_recorder();
    let _ = channel.subscribe_health(record);

    healths
}

pub type AddRequestSlot = Rc<RefCell<Option<(provider::Add, Responder<i64>)>>>;

pub fn store_add_requests(calculator: &Channel<Calculator, Memory>) -> AddRequestSlot {
    let request_slot = Rc::new(RefCell::new(None));

    calculator.handle({
        let request_slot = Rc::clone(&request_slot);

        move |add: provider::Add, response, _next| {
            *request_slot.borrow_mut() = Some((add, response));
        }
    });

    request_slot
}

pub fn create_log_recorder(calculator: &Channel<Calculator, Memory>) -> Rc<RefCell<Vec<String>>> {
    let (records, record) = create_recorder();

    calculator.subscribe::<provider::Log>(move |log, _next| record(log.text.to_owned()));

    records
}

pub struct Logger(pub Rc<RefCell<Vec<String>>>);

impl CalculatorRouter for Logger {
    fn handle_log(&self, message: LogRef<'_>, next: NextNotification<provider::Log<'static>>) {
        self.0.borrow_mut().push(message.text.to_string());
        next.call(message);
    }
}

pub fn create_notification_sequence(count: usize, last: Frame) -> Vec<Frame> {
    let progress = validation::create_progress(Vec::new());
    let mut frames: Vec<_> = (0..count)
        .map(|_| Frame::Message {
            type_id: Progress::ID,
            id: None,
            body: encode_bytes(&progress),
        })
        .collect();

    frames.push(last);

    frames
}

pub fn post_frames(queue: &MemoryQueue, frames: Vec<Frame>) {
    queue.post(
        Role::Client,
        create_batch(Role::Provider, CONNECTION, frames).encode(),
    );
}
