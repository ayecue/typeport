use std::rc::Rc;

use duplex_core::{ConnectionId, Peer};
use duplex_transport::Driver;
use duplex_transport::frame::{CORE_MAJOR, Frame, FrameReader};
use typecast_stream::ChunkOutcome;

use super::SliceInput;
use crate::codec::BodyBuffer;

impl<P: Peer, D: Driver> SliceInput<'_, P, D> {
    pub(super) fn receive_fragment(
        &self,
        connection: Option<ConnectionId>,
        core: u8,
        bytes: &[u8],
        ends: bool,
    ) {
        if connection
            .is_some_and(|id| core != CORE_MAJOR || !self.exchange.lifecycle.is_current(id))
        {
            return;
        }

        let result = if connection.is_none() {
            self.input.fragments.add_handshake(bytes, ends)
        } else {
            self.input
                .fragments
                .add_data(bytes, ends, self.exchange.settings.max_message)
        };
        let batch_bytes = match result.outcome {
            ChunkOutcome::Complete(bytes) => bytes,
            ChunkOutcome::Incomplete => {
                if result.is_notification
                    && let Some(mark) = self.transport.reserve_fragment_mark()
                {
                    self.input.fragments.set_mark(mark);
                }

                return;
            }
            ChunkOutcome::Refusal => {
                if connection.is_some() {
                    self.remove_fragment_mark();
                }

                if let Some(head) = result.refusal_head {
                    self.frame_limits()
                        .refuse_over_limit(connection, Some(head.kind), head.id);
                }

                return;
            }
        };
        let batch = BodyBuffer::Chunk(Rc::new(batch_bytes));
        let bytes = batch.as_slice();
        let mut active = false;
        let mark = connection.and_then(|_| self.input.fragments.take_mark());

        for frame in FrameReader::new(bytes, 0..bytes.len()).with_core(core) {
            if self.transport.reason().is_some() {
                break;
            }

            let Ok(frame) = frame else {
                self.transport.reject_slice();
                break;
            };

            if core != CORE_MAJOR
                && !matches!(&frame, Frame::Control(control) if control.is_stable())
            {
                continue;
            }

            if !matches!(frame, Frame::Fragment { .. }) {
                self.route(connection, core, frame, &batch, &mut active, mark);
            }
        }

        if let Some(mark) = mark {
            self.transport.release_fragment_mark(mark);
        }
    }

    pub(super) fn remove_fragment_mark(&self) {
        if let Some(mark) = self.input.fragments.take_mark() {
            self.transport.release_fragment_mark(mark);
        }
    }
}
