use std::future::Future;

use duplex_core::{ClientSide, ProviderSide, Role};
use duplex_transport::RoleAttachment;
use duplex_transport::frame::{BatchWriter, CORE_MAJOR, Control, FrameEncoder, Route, SliceKey};
use tokio::runtime::Builder;
use tokio::task::LocalSet;
use typecast_binary::BinaryWriter;

use crate::StreamFamily;

pub struct FrameSupport;

impl FrameSupport {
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
}

pub struct ClientRoles;

impl RoleAttachment for ClientRoles {
    type Side = ClientSide;
    type TransportKind = StreamFamily;
}

pub struct ProviderRoles;

impl RoleAttachment for ProviderRoles {
    type Side = ProviderSide;
    type TransportKind = StreamFamily;
}

pub struct RuntimeSupport;

impl RuntimeSupport {
    pub fn run_local<F: Future>(future: F) -> F::Output {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime builds");

        LocalSet::new().block_on(&runtime, future)
    }
}
