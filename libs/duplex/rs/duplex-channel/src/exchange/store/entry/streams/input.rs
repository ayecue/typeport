use std::task::Waker;
use std::time::Duration;

use duplex_core::ConnectionId;
use duplex_core::definition::FrameKind;

use crate::exchange::Event;
use crate::exchange::store::entry::{CreditTarget, Entry};
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::OutboundState;
use crate::exchange::store::stream::{InputHandle, MESSAGE_STREAM};
use crate::keys::EntryId;

impl Entry {
    pub(in crate::exchange::store) fn has_input(&self) -> bool {
        self.streams
            .as_ref()
            .is_some_and(|streams| streams.input.is_some())
    }

    pub(in crate::exchange::store::entry) fn input_mut(&mut self) -> Option<&mut InputHandle> {
        self.streams.as_mut()?.input.as_mut()
    }

    pub(in crate::exchange::store) fn credit_target(
        &self,
        id: EntryId,
        current_connection: Option<ConnectionId>,
    ) -> Option<CreditTarget> {
        let input = self.streams.as_ref()?.input.as_ref()?;
        let (kind, connection) = match self.flow {
            Flow::Outbound(OutboundState::Response(_)) => {
                (FrameKind::ResponseCredit, current_connection?)
            }
            _ => (FrameKind::MessageCredit, self.connection()?),
        };

        Some(CreditTarget {
            id,
            kind,
            connection,
            exchange_id: self.exchange_id,
            input_complete: input.is_complete(),
        })
    }

    pub(in crate::exchange::store) fn inbound_stream_target(
        &mut self,
        refresh_deadline: impl FnOnce(u32) -> Option<Duration>,
    ) -> Option<(u32, u32, u32)> {
        let streams = self
            .streams
            .as_ref()
            .filter(|streams| streams.input.is_some())?;
        let target = (
            streams.remote_type_id,
            self.type_id,
            streams.items[MESSAGE_STREAM],
        );

        if let Some(at) = refresh_deadline(self.type_id) {
            self.set_deadline(at);
        }

        Some(target)
    }

    pub(in crate::exchange::store) fn push_inbound_stream_event(
        &mut self,
        event: Event,
        count_item: bool,
    ) -> (bool, Option<Waker>) {
        if count_item {
            self.count_item(MESSAGE_STREAM);
        }

        let Some(input) = self.input_mut() else {
            return (false, None);
        };

        (true, input.push(event))
    }

    pub(in crate::exchange::store) fn clear_input(&mut self) {
        if let Some(streams) = self.streams.as_mut() {
            streams.input = None;
        }
    }
}
