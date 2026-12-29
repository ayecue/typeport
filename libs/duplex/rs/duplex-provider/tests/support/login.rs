use std::rc::Rc;

use duplex_channel::endpoint::Payload;
use duplex_core::{CORE, ErrorCode, FrameKind, Protocol, Role};
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::login_provider::{Credentials, Login, Service};
use duplex_test_support::{Memory, MemoryQueue};
use duplex_transport::Transport;
use duplex_transport::frame::{
    BatchReader, BatchWriter, CORE_MAJOR, Control, FrameEncoder, FrameReader, Route, SliceKey,
};
use typecast_binary::{Binary, BinaryReader, BinaryWriter};

pub struct LoginFixture {
    pub channel: ProviderChannel<Service, Memory>,
    provider: Transport<Memory>,
    _client: Transport<Memory>,
    queue: MemoryQueue,
}

impl LoginFixture {
    pub fn attach(
        channel: ProviderChannel<Service, Memory>,
        provider: Transport<Memory>,
        client: Transport<Memory>,
        queue: MemoryQueue,
    ) -> Self {
        Self {
            channel,
            provider,
            _client: client,
            queue,
        }
    }

    pub fn deliver_open(&self, open_id: u32, user: &str, token: &str) {
        let payload = Payload::encode::<Binary, _>(
            &Credentials {
                user: user.to_owned(),
                token: token.to_owned(),
            },
            Login::OPEN_LAYOUT,
        )
        .expect("credentials encode");

        let control = Control::Open {
            id: open_id,
            core: CORE,
            protocol: Login::VERSION,
            fingerprint: Login::VERSIONS[0].fingerprint,
            payload,
        };

        self.deliver_control(&control);
    }

    pub fn flush(&self) {
        self.queue.run_tasks();
    }

    pub fn deliver_close(&self, reason: ErrorCode) {
        self.deliver_control(&Control::Close { reason });
    }

    pub fn outgoing_controls(&self) -> Vec<Control> {
        self.queue.run_tasks();

        let mut controls = Vec::new();

        for batch in self.queue.queued_batches() {
            let reader = BatchReader::new(batch.as_slice()).expect("outgoing batch parses");

            for slice in reader {
                let slice = slice.expect("slice parses");
                let mut frames = FrameReader::new(batch.as_slice(), slice.frames);

                while let Some(frame) = frames.read_raw().expect("raw frame parses") {
                    let Ok(kind) = FrameKind::try_from(u32::from(frame.kind)) else {
                        continue;
                    };
                    let mut reader = BinaryReader::new(&batch[frame.payload]);

                    if let Ok(control) = Control::read(kind, &mut reader) {
                        controls.push(control);
                    }
                }
            }
        }

        controls
    }

    fn deliver_control(&self, control: &Control) {
        let mut frames = BinaryWriter::new();
        let last = {
            let mut encoder = FrameEncoder::new(&mut frames, BinaryWriter::NEWEST_MINOR);

            encoder.write_control(control).expect("control encodes");

            encoder.last_frame_start().expect("frame written")
        };
        let mut batch = BinaryWriter::new();

        BatchWriter::new(&mut batch, CORE_MAJOR, 1)
            .and_then(|mut writer| {
                writer.write_slice(
                    SliceKey::NoAlias(Route {
                        from: Role::Client,
                        channel: Login::CHANNEL_ID,
                        connection: None,
                    }),
                    frames.as_slice(),
                    last,
                )
            })
            .expect("batch encodes");

        self.provider
            .downgrade()
            .receive(Rc::<[u8]>::from(batch.into_bytes()));
        self.queue.run_tasks();
    }
}
