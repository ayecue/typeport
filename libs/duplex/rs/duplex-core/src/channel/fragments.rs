use std::rc::Rc;

use typecast_stream::ChunkOutcome;

use super::message::{BodyBuffer, Event};
use super::state::ChannelState;
use crate::connection_id::ConnectionId;
use crate::definition::{ErrorCode, FrameKind};
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::{CORE_MAJOR, Control, Frame, FrameHead, FrameReader};
use crate::protocol::Peer;

impl<P: Peer, D: Driver> ChannelState<P, D> {
    pub(super) fn receive_fragment(
        self: &Rc<Self>,
        connection: Option<ConnectionId>,
        core: u8,
        bytes: &[u8],
        ends: bool,
    ) {
        if connection.is_some_and(|id| core != CORE_MAJOR || !self.is_current(id)) {
            return;
        }

        let mut refusal_head = None;
        let mut is_notification = false;
        // A repeated Open uses route zero even while the active route is assembling a message.
        let outcome = if connection.is_none() {
            self.handshake_fragments
                .borrow_mut()
                .get_or_insert_default()
                .add(bytes, ends, |first| {
                    let head = FrameHead::read(first)?;
                    Control::is_control(head.kind).then_some(head.length)
                })
        } else {
            self.fragments.borrow_mut().add(bytes, ends, |first| {
                let head = FrameHead::read(first);
                let is_over_limit = |head: FrameHead| {
                    head.length > self.settings.max_message && !Control::is_control(head.kind)
                };

                match head {
                    Some(head) if !is_over_limit(head) => {
                        is_notification = head.kind == FrameKind::Message && head.id.is_none();

                        Some(head.length)
                    }
                    head => {
                        refusal_head = head;

                        None
                    }
                }
            })
        };
        let batch_bytes = match outcome {
            ChunkOutcome::Complete(bytes) => bytes,
            ChunkOutcome::Incomplete => {
                if is_notification && let Some(transport) = self.transport.upgrade() {
                    transport.add_fragment_mark(self.endpoint());
                }

                return;
            }
            ChunkOutcome::Refusal => {
                if connection.is_some() {
                    self.remove_fragment_mark();
                }
                if let Some(head) = refusal_head {
                    self.refuse_over_limit(connection, Some(head.kind), head.id);
                }

                return;
            }
        };
        let batch = BodyBuffer::Chunk(Rc::new(batch_bytes));
        let bytes = batch.as_slice();
        let mut active = false;

        if connection.is_some()
            && let Some(transport) = self.transport.upgrade()
        {
            transport.fill_fragment_mark(self.endpoint());
        }

        for frame in FrameReader::new(bytes, 0..bytes.len()) {
            let Ok(frame) = frame else {
                break;
            };

            if core != CORE_MAJOR
                && !matches!(&frame, Frame::Control(control) if control.is_stable())
            {
                continue;
            }

            if !matches!(frame, Frame::Fragment { .. }) {
                self.route(connection, frame, &batch, &mut active);
            }
        }

        if connection.is_some() {
            self.remove_fragment_mark();
        }
    }

    pub(super) fn remove_fragment_mark(&self) {
        if let Some(transport) = self.transport.upgrade() {
            transport.remove_fragment_mark(self.endpoint());
        }
    }

    pub(super) fn refuse_over_limit(
        self: &Rc<Self>,
        connection: Option<ConnectionId>,
        kind: Option<FrameKind>,
        id: Option<u32>,
    ) {
        let (Some(connection), Some(kind), Some(id)) = (connection, kind, id) else {
            return;
        };
        if !self.is_current(connection) {
            return;
        }

        match kind {
            FrameKind::Message => {
                if self.messages.borrow().find_inbound_id(id).is_none() {
                    self.write_rejection(connection, id, ErrorCode::Overload);
                }
            }
            FrameKind::MessageItem | FrameKind::MessageEnd => {
                let exchange_id = self.messages.borrow().find_inbound_id(id);

                if let Some(id) = exchange_id {
                    self.reject_inbound(id, ErrorCode::Overload);
                }
            }
            FrameKind::ResponseStart | FrameKind::ResponseItem => {
                let exchange_id = self.messages.borrow().find_outbound_id(id);

                if let Some(id) = exchange_id {
                    self.cancel_outbound(id, ErrorCode::Overload);
                }
            }
            FrameKind::ResponseEnd | FrameKind::Failure => {
                let entry = self.messages.borrow().find_outbound_id(id);
                if let Some(entry) = entry {
                    let error = Error::Rejection(ErrorCode::Overload);
                    self.release_on_settle(entry, Event::Error(error.clone()), &error);
                }
            }
            _ => {}
        }
    }
}
