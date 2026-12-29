use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use duplex_core::Role;
use duplex_transport::frame::{BatchWriter, CORE_MAJOR, Control, FrameEncoder, Route, SliceKey};
use typecast_binary::BinaryWriter;

use crate::frames::{Frame, Slice, Version};

pub struct FrameFixture;

impl FrameFixture {
    pub fn ping_batch() -> Vec<u8> {
        let mut frames = BinaryWriter::default();
        let last = {
            let mut encoder = FrameEncoder::new(&mut frames, BinaryWriter::NEWEST_MINOR);

            encoder
                .write_control(&Control::Ping)
                .expect("ping control encodes");

            encoder.last_frame_start().expect("frame start")
        };
        let mut batch = BinaryWriter::default();

        BatchWriter::new(&mut batch, CORE_MAJOR, 1)
            .and_then(|mut writer| {
                writer.write_slice(
                    SliceKey::NoAlias(Route {
                        from: Role::Provider,
                        channel: 1,
                        connection: None,
                    }),
                    frames.as_slice(),
                    last,
                )
            })
            .expect("batch encodes");

        batch.into_bytes()
    }

    pub fn all_frames() -> Vec<Frame> {
        let version = Version { major: 1, minor: 2 };

        vec![
            Frame::Message {
                type_id: 0x7fff_ffff,
                id: None,
                body: vec![1, 2, 3],
            },
            Frame::Message {
                type_id: 0,
                id: Some(u32::MAX),
                body: Vec::new(),
            },
            Frame::ResponseEnd {
                id: 7,
                body: vec![9],
            },
            Frame::Failure {
                id: 8,
                code: 16,
                body: vec![4, 5],
            },
            Frame::Listen,
            Frame::Open {
                id: u32::MAX,
                core: version,
                protocol: version,
                fingerprint: 0xdead_beef,
                payload: vec![10, 11],
            },
            Frame::Ack {
                id: 1,
                connection: 2,
                core: version,
                protocol: version,
                fingerprint: 99,
                deprecation: None,
                payload: vec![12],
            },
            Frame::Ack {
                id: 3,
                connection: 4,
                core: version,
                protocol: version,
                fingerprint: 100,
                deprecation: Some("use a newer minor".to_owned()),
                payload: vec![],
            },
            Frame::Refuse {
                id: 5,
                reason: 3,
                core: version,
                protocol: version,
                majors: vec![1, 3],
                payload: vec![13],
            },
            Frame::Refuse {
                id: 6,
                reason: 11,
                core: version,
                protocol: version,
                majors: Vec::new(),
                payload: Vec::new(),
            },
            Frame::Ping,
            Frame::Pong,
            Frame::Close { reason: 5 },
            Frame::Cancel { id: u32::MAX },
            Frame::ResponseStart {
                id: 20,
                body: vec![1],
            },
            Frame::ResponseItem {
                id: 21,
                body: vec![2, 3],
            },
            Frame::ResponseCredit { id: 22, count: 16 },
            Frame::MessageItem {
                id: 23,
                body: vec![4],
            },
            Frame::MessageEnd {
                id: 24,
                body: vec![5],
            },
            Frame::MessageCredit { id: 25, count: 8 },
            Frame::Fragment {
                is_last: false,
                bytes: vec![1, 2],
            },
            Frame::Fragment {
                is_last: true,
                bytes: vec![3],
            },
            Frame::Unknown {
                kind: 99,
                payload: vec![0xaa, 0x55],
            },
        ]
    }

    pub fn route_slice(channel: u32, connection: u32, frames: Vec<Frame>) -> Slice {
        Slice {
            core: crate::frames::CORE,
            channel,
            sender: 1,
            connection,
            frames,
        }
    }
}

pub struct FlagFuture {
    flag: Rc<Cell<bool>>,
    completions: Rc<Cell<u32>>,
}

impl FlagFuture {
    pub fn create(flag: Rc<Cell<bool>>, completions: Rc<Cell<u32>>) -> Self {
        Self { flag, completions }
    }
}

impl Future for FlagFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Self::Output> {
        if self.flag.get() {
            self.completions.set(self.completions.get() + 1);

            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

pub struct WakeOnceFuture {
    polled_once: bool,
}

impl WakeOnceFuture {
    pub fn create() -> Self {
        Self { polled_once: false }
    }
}

impl Future for WakeOnceFuture {
    type Output = u32;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        if self.polled_once {
            Poll::Ready(42)
        } else {
            self.polled_once = true;
            context.waker().wake_by_ref();

            Poll::Pending
        }
    }
}
