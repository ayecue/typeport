use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_channel::endpoint::Payload;
use duplex_core::{ConnectionId, ErrorCode, FrameKind, Peer, Protocol, Role, Version};
use duplex_test_support::fixtures::login_client::{Credentials, Member};
use duplex_test_support::{Memory, MemoryQueue};
use duplex_transport::Transport;
use duplex_transport::frame::{
    BatchReader, BatchWriter, CORE_MAJOR, Control, FrameEncoder, FrameReader, Route, SliceKey,
};
use typecast_binary::{Binary, BinaryReader, BinaryWriter};

use crate::ClientChannel;

pub type LoginProtocol = <Member as Peer>::Protocol;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenInfo {
    pub id: u32,
    pub core: Version,
    pub protocol: Version,
    pub fingerprint: u32,
}

pub struct HandshakeHarness {
    pub client: ClientChannel<Member, Memory>,
    transport: Transport<Memory>,
    _peer: Transport<Memory>,
    queue: MemoryQueue,
    pub open: OpenInfo,
    pub connection: ConnectionId,
}

impl HandshakeHarness {
    pub fn start() -> Self {
        let (near, far, queue) = Memory::create_transports();
        let client =
            crate::Client::<Member, _>::new(&near, ChannelOptions::without_health_checks())
                .open(&Credentials {
                    user: "ada".to_owned(),
                    token: "secret".to_owned(),
                })
                .expect("client open call succeeds");

        let open = Self::read_open(&queue);

        Self {
            client,
            transport: near,
            _peer: far,
            queue,
            open,
            connection: ConnectionId::new(77).expect("non-zero connection id"),
        }
    }

    pub fn send_control(&self, control: &Control) {
        let bytes = Self::encode_control(control, Role::Provider);

        self.transport.downgrade().receive(Rc::<[u8]>::from(bytes));
        self.queue.run_tasks();
    }

    pub fn ack(
        &self,
        session: &<LoginProtocol as Protocol>::Ack,
        deprecation: Option<String>,
    ) -> Control {
        let payload = Payload::encode::<Binary, _>(session, LoginProtocol::ACK_LAYOUT)
            .expect("session ack payload encodes");

        Control::Ack {
            id: self.open.id,
            connection: self.connection,
            core: self.open.core,
            protocol: self.open.protocol,
            fingerprint: self.open.fingerprint,
            deprecation,
            payload,
        }
    }

    pub fn refuse(
        &self,
        reason: ErrorCode,
        core: Version,
        protocol: Version,
        majors: Vec<u16>,
        payload: Vec<u8>,
    ) -> Control {
        Control::Refuse {
            id: self.open.id,
            reason,
            core,
            protocol,
            majors,
            payload,
        }
    }

    pub fn with_id(control: &Control, new_id: u32) -> Control {
        let mut control = control.clone();

        match &mut control {
            Control::Ack { id, .. } | Control::Refuse { id, .. } => *id = new_id,
            _ => panic!("expected Open, Ack or Refuse control"),
        }

        control
    }

    pub fn with_fingerprint(control: &Control, value: u32) -> Control {
        let mut control = control.clone();
        let Control::Ack { fingerprint, .. } = &mut control else {
            panic!("expected Ack control");
        };

        *fingerprint = value;

        control
    }

    pub fn with_core(control: &Control, value: Version) -> Control {
        let mut control = control.clone();
        let Control::Ack { core, .. } = &mut control else {
            panic!("expected Ack control");
        };

        *core = value;

        control
    }

    pub fn with_payload(control: &Control, value: Vec<u8>) -> Control {
        let mut control = control.clone();

        match &mut control {
            Control::Ack { payload, .. } | Control::Refuse { payload, .. } => *payload = value,
            _ => panic!("expected Ack or Refuse control"),
        }

        control
    }

    fn read_open(queue: &MemoryQueue) -> OpenInfo {
        for batch in queue.queued_batches() {
            let reader = BatchReader::new(batch.as_slice()).expect("outgoing batch parses");

            for slice in reader {
                let slice = slice.expect("slice parses");
                let mut frames = FrameReader::new(batch.as_slice(), slice.frames);

                while let Some(frame) = frames.read_raw().expect("raw frame parses") {
                    let Ok(kind) = FrameKind::try_from(u32::from(frame.kind)) else {
                        continue;
                    };
                    let mut reader = BinaryReader::new(&batch[frame.payload]);

                    if let Ok(Control::Open {
                        id,
                        core,
                        protocol,
                        fingerprint,
                        ..
                    }) = Control::read(kind, &mut reader)
                    {
                        return OpenInfo {
                            id,
                            core,
                            protocol,
                            fingerprint,
                        };
                    }
                }
            }
        }

        panic!("client emitted no Open control frame");
    }

    fn encode_control(control: &Control, from: Role) -> Vec<u8> {
        let mut frames = BinaryWriter::new();
        let last = {
            let mut encoder = FrameEncoder::new(&mut frames, BinaryWriter::NEWEST_MINOR);

            encoder
                .write_control(control)
                .expect("control frame encodes");

            encoder
                .last_frame_start()
                .expect("at least one frame written")
        };
        let mut batch = BinaryWriter::new();

        BatchWriter::new(&mut batch, CORE_MAJOR, 1)
            .and_then(|mut writer| {
                writer.write_slice(
                    SliceKey::NoAlias(Route {
                        from,
                        channel: LoginProtocol::CHANNEL_ID,
                        connection: None,
                    }),
                    frames.as_slice(),
                    last,
                )
            })
            .expect("control batch encodes");

        batch.into_bytes()
    }
}
