use std::ops::Range;

use duplex_core::{ConnectionId, FrameKind};
use duplex_transport::endpoint::Inbound;
use duplex_transport::frame::{Control, FrameReader};
use typecast_binary::BinaryReader;

use super::{RelayClose, RelayForwarder};

impl RelayForwarder {
    pub(super) fn track_connection(
        close: &RelayClose,
        route: Option<ConnectionId>,
        batch: &[u8],
        frames: Range<usize>,
    ) {
        if route.is_some() && close.connection().is_none() {
            close.set_connection(route);
        }

        let mut reader = FrameReader::new(batch, frames);

        while let Ok(Some(frame)) = reader.read_raw() {
            match FrameKind::try_from(u32::from(frame.kind)) {
                Ok(FrameKind::Ack) => {
                    let payload = &mut BinaryReader::new(&batch[frame.payload]);

                    if let Ok(Control::Ack { connection, .. }) =
                        Control::read(FrameKind::Ack, payload)
                    {
                        close.set_connection(Some(connection));
                    }
                }
                Ok(FrameKind::Close) if route == close.connection() => close.set_connection(None),
                _ => {}
            }
        }
    }

    pub(crate) fn track_inbound(close: &RelayClose, slices: &[Inbound<'_>]) {
        for inbound in slices {
            Self::track_connection(
                close,
                inbound.connection,
                inbound.batch,
                inbound.frames.clone(),
            );
        }
    }
}

#[cfg(test)]
#[path = "tests/connection.rs"]
mod tests;
