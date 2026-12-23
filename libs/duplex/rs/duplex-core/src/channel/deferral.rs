use std::collections::{BTreeMap, VecDeque};
use std::rc::Weak;

use super::state::ChannelState;
use crate::connection_id::ConnectionId;
use crate::definition::FrameKind;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::{FrameEncoder, Rejection};
use crate::protocol::Peer;
use crate::transport::TransportState;

/// The peer waits for these frames, so an overload defers them.
pub(crate) enum DeferrableFrame {
    Credit {
        kind: FrameKind,
        exchange_id: u32,
        count: u32,
    },
    Cancel {
        exchange_id: u32,
    },
    Rejection {
        exchange_id: u32,
        rejection: Rejection,
    },
}

impl DeferrableFrame {
    fn write(&self, frames: &mut FrameEncoder<'_>) -> Result<(), Error> {
        match self {
            Self::Credit {
                kind,
                exchange_id,
                count,
            } => frames.write_credit(*kind, *exchange_id, *count),
            Self::Cancel { exchange_id } => frames.write_cancel(*exchange_id),
            Self::Rejection {
                exchange_id,
                rejection,
            } => frames.write_rejection(*exchange_id, rejection),
        }
    }
}

/// Open exchanges bound the number of credits and cancellations. Rejections outlive their exchange,
/// so they need a limit.
#[derive(Default)]
pub(crate) struct DeferredFrames {
    credits: BTreeMap<(FrameKind, u32), u32>,
    cancellations: VecDeque<u32>,
    rejections: VecDeque<(u32, Rejection)>,
}

impl DeferredFrames {
    fn is_empty(&self) -> bool {
        self.credits.is_empty() && self.cancellations.is_empty() && self.rejections.is_empty()
    }

    fn push(&mut self, frame: DeferrableFrame, rejection_limit: usize) {
        match frame {
            DeferrableFrame::Credit {
                kind,
                exchange_id,
                count,
            } => *self.credits.entry((kind, exchange_id)).or_default() += count,
            DeferrableFrame::Cancel { exchange_id } => self.cancellations.push_back(exchange_id),
            DeferrableFrame::Rejection {
                exchange_id,
                rejection,
            } => {
                if self.rejections.len() < rejection_limit {
                    self.rejections.push_back((exchange_id, rejection));
                }
            }
        }
    }

    fn pop(&mut self) -> Option<DeferrableFrame> {
        if let Some(((kind, exchange_id), count)) = self.credits.pop_first() {
            return Some(DeferrableFrame::Credit {
                kind,
                exchange_id,
                count,
            });
        }

        if let Some(exchange_id) = self.cancellations.pop_front() {
            return Some(DeferrableFrame::Cancel { exchange_id });
        }

        let (exchange_id, rejection) = self.rejections.pop_front()?;

        Some(DeferrableFrame::Rejection {
            exchange_id,
            rejection,
        })
    }

    pub(super) fn discard_credit(&mut self, kind: FrameKind, exchange_id: u32) {
        self.credits.remove(&(kind, exchange_id));
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

impl<P: Peer, D: Driver> ChannelState<P, D> {
    pub(crate) fn write_or_defer(&self, connection: ConnectionId, frame: DeferrableFrame) {
        if !self.is_current(connection) {
            return;
        }

        let Some(transport) = self.transport.upgrade() else {
            return;
        };

        if self.flush_deferred_frames() && transport.has_capacity() {
            self.write_deferrable_frame(&transport, connection, &frame);

            return;
        }

        self.deferred_frames
            .borrow_mut()
            .push(frame, self.settings.limits.incoming_items);
        self.schedule_write_retry(&transport);
    }

    /// Returns false if frames remain because the bytes awaiting transmission reached their limit.
    pub(crate) fn flush_deferred_frames(&self) -> bool {
        if self.deferred_frames.borrow().is_empty() {
            return true;
        }

        let Some(transport) = self.transport.upgrade() else {
            return true;
        };
        let Some(connection) = self.current_connection() else {
            return true;
        };

        loop {
            if !transport.has_capacity() {
                self.schedule_write_retry(&transport);

                return false;
            }

            let next = self.deferred_frames.borrow_mut().pop();
            let Some(frame) = next else {
                return true;
            };

            self.write_deferrable_frame(&transport, connection, &frame);
            if self.deferred_frames.borrow().is_empty() {
                return true;
            }
        }
    }

    fn write_deferrable_frame(
        &self,
        transport: &TransportState<D>,
        connection: ConnectionId,
        frame: &DeferrableFrame,
    ) {
        let Some(session) = self.find_session(connection) else {
            return;
        };
        let _ = transport.write(
            Self::create_route(Some(connection)),
            self.settings.bundle,
            session.minor(),
            self.settings.max_message,
            |frames| frame.write(frames),
        );
    }

    pub(super) fn schedule_write_retry(&self, transport: &TransportState<D>) {
        if self.write_retry.borrow().is_some() {
            return;
        }

        let this = Weak::clone(&self.this);
        let timer = transport.schedule_capacity_retry(move || {
            let Some(channel) = this.upgrade() else {
                return;
            };

            channel.write_retry.take();
            if let Ok(Some((connection, session))) = channel.active_target()
                && channel.flush_deferred_frames()
            {
                channel.flush_queue(connection, &session);
            }
        });

        self.write_retry.replace(Some(timer));
    }
}
