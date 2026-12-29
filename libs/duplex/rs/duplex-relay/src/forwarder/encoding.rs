use duplex_core::{ConnectionId, ErrorCode};
use duplex_transport::endpoint::Inbound;
use duplex_transport::frame::{BatchWriter, CORE_MAJOR, Control, FrameEncoder, Route, SliceKey};
use typecast_binary::BinaryWriter;

use super::RelayForwarder;

const ONE_SLICE: u32 = 1;

impl RelayForwarder {
    pub(crate) fn encode_close_batch(
        &self,
        batch: &mut BinaryWriter,
        connection: ConnectionId,
        reason: ErrorCode,
    ) -> Option<Vec<u8>> {
        let mut frames = BinaryWriter::default();
        let mut encoder = FrameEncoder::new(&mut frames, BinaryWriter::NEWEST_MINOR);
        let last = encoder
            .write_control(&Control::Close { reason })
            .ok()
            .and(encoder.last_frame_start())?;
        let key = SliceKey::NoAlias(Route {
            from: self.local_role.opposite(),
            channel: self.channel,
            connection: Some(connection),
        });

        BatchWriter::new(batch, CORE_MAJOR, ONE_SLICE)
            .and_then(|mut writer| writer.write_slice(key, frames.as_slice(), last))
            .ok()?;

        Some(batch.as_slice().to_vec())
    }

    pub(crate) fn encode_inbound_slices(
        &self,
        batch: &mut BinaryWriter,
        slices: &[Inbound<'_>],
    ) -> Option<Vec<u8>> {
        let slice_count = u32::try_from(slices.len()).expect("slice count exceeds u32");
        let mut writer = BatchWriter::new(batch, slices[0].core, slice_count).ok()?;

        for inbound in slices {
            let route = Route {
                from: self.local_role.opposite(),
                channel: self.channel,
                connection: inbound.connection,
            };

            writer
                .write_raw_slice(
                    SliceKey::NoAlias(route),
                    &inbound.batch[inbound.frames.clone()],
                )
                .ok()?;
        }

        Some(batch.as_slice().to_vec())
    }
}
