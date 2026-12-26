use std::task::{Context, Poll, ready};
use std::time::Duration;

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use crate::exchange::store::entry::Entry;
use crate::exchange::store::stream::{MESSAGE_STREAM, OutputHandle, RESPONSE_STREAM};

impl Entry {
    pub(in crate::exchange::store) fn awaits_output_credit(&self) -> bool {
        self.streams
            .as_ref()
            .and_then(|streams| streams.output.as_ref())
            .is_some_and(OutputHandle::awaits_credit)
    }

    pub(in crate::exchange::store::entry) fn output_mut(&mut self) -> Option<&mut OutputHandle> {
        self.streams.as_mut()?.output.as_mut()
    }

    pub(in crate::exchange::store) fn verify_output(&self) -> Result<(), Error> {
        if let Some(error) = self
            .streams
            .as_ref()
            .and_then(|streams| streams.output.as_ref())
            .and_then(OutputHandle::error)
        {
            return Err(error.clone());
        }

        if self.is_active() {
            return Ok(());
        }

        self.verify_request_output()
    }

    pub(in crate::exchange::store) fn acquire_outbound_stream(
        &mut self,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(u32, u32, u32), Error>> {
        if let Some(context) = context {
            let output = self
                .output_mut()
                .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

            ready!(output.poll_take(context))?;
        }

        self.verify_request_output()?;

        Poll::Ready(Ok((
            self.exchange_id,
            self.type_id,
            self.count_items(MESSAGE_STREAM),
        )))
    }

    pub(in crate::exchange::store) fn acquire_response_target(
        &mut self,
        context: Option<&mut Context<'_>>,
        refresh_deadline: impl FnOnce(u32) -> Option<Duration>,
    ) -> Poll<Result<(u32, u32, ConnectionId, u32), Error>> {
        if let Some(context) = context {
            let output = self
                .output_mut()
                .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

            ready!(output.poll_take(context))?;
        }

        if let Some(at) = refresh_deadline(self.type_id) {
            self.set_deadline(at);
        }

        let connection = self
            .connection()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        Poll::Ready(Ok((
            self.exchange_id,
            self.type_id,
            connection,
            self.count_items(RESPONSE_STREAM),
        )))
    }

    pub(in crate::exchange::store) fn finish_bulk_items(
        &mut self,
        stream: usize,
        remaining_credit: u32,
        item_count: u32,
        refresh_deadline: impl FnOnce(u32) -> Option<Duration>,
    ) {
        if let Some(streams) = self.streams.as_mut() {
            if let Some(output) = &mut streams.output {
                output.release(remaining_credit);
            }

            streams.items[stream] = item_count;
        }

        if let Some(at) = refresh_deadline(self.type_id) {
            self.set_deadline(at);
        }
    }

    pub(in crate::exchange::store) fn clear_output(&mut self) {
        if let Some(streams) = self.streams.as_mut() {
            streams.output = None;
        }
    }
}
