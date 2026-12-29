use duplex_core::ConnectionId;
use duplex_transport::Error;
use duplex_transport::frame::{FrameEncoder, MessageSegment, Rejection};

use crate::codec::{Payload, RawPayload};
use crate::exchange::ExchangeStore;
use crate::exchange::store::CreditTarget;
use crate::keys::EntryId;

/// The peer waits for these frames, so an overload defers them.
pub(in crate::channel) enum DeferrableFrame {
    Credit {
        target: CreditTarget,
        count: u32,
    },
    Cancel {
        id: EntryId,
        exchange_id: u32,
    },
    Rejection {
        exchange_id: u32,
        rejection: Rejection,
    },
    RawSegment {
        segment: MessageSegment,
        exchange_id: u32,
        payload: Vec<u8>,
    },
}

impl DeferrableFrame {
    pub(in crate::channel::output) fn is_current(
        &self,
        store: &ExchangeStore,
        connection: ConnectionId,
    ) -> bool {
        match self {
            Self::Credit { target, .. } => {
                store.streams().credit_target(target.id, Some(connection)) == Some(*target)
            }
            Self::Cancel { id, exchange_id } => {
                store.find_response_target(*exchange_id) == Some(*id)
            }
            Self::Rejection { .. } | Self::RawSegment { .. } => true,
        }
    }

    pub(in crate::channel) fn write(&self, frames: &mut FrameEncoder<'_>) -> Result<(), Error> {
        match self {
            Self::Credit { target, count } => {
                frames.write_credit(target.kind, target.exchange_id, *count)
            }
            Self::Cancel { exchange_id, .. } => frames.write_cancel(*exchange_id),
            Self::Rejection {
                exchange_id,
                rejection,
            } => frames.write_rejection(*exchange_id, rejection),
            Self::RawSegment {
                segment,
                exchange_id,
                payload,
            } => frames.write_segment(*segment, *exchange_id, |writer| {
                RawPayload(payload).encode_into(writer)
            }),
        }
    }
}
