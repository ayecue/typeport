use std::rc::Weak;

use super::state::ChannelState;
use crate::connection_id::ConnectionId;
use crate::definition::FrameKind;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::{FrameEncoder, Rejection};
use crate::protocol::Peer;
use crate::transport::TransportState;

/// A frame the peer waits for, so an overload must delay it instead of dropping it.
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

impl<P: Peer, D: Driver> ChannelState<P, D> {
    pub(crate) fn write_or_defer(&self, connection: ConnectionId, frame: DeferrableFrame) {
        if !self.is_current(connection) {
            return;
        }

        let mut deferred_frames = self.deferred_frames.borrow_mut();

        // The peer controls the number of rejections, unlike that of credits and cancellations.
        if matches!(frame, DeferrableFrame::Rejection { .. })
            && deferred_frames.len() >= self.settings.limits.incoming_items
        {
            return;
        }

        deferred_frames.push_back(frame);
        drop(deferred_frames);
        self.flush_deferred_frames();
    }

    /// Returns false if frames remain because the bytes awaiting transmission reached their limit.
    pub(crate) fn flush_deferred_frames(&self) -> bool {
        if self.deferred_frames.borrow().is_empty() {
            return true;
        }

        let Some(transport) = self.transport.upgrade() else {
            return true;
        };
        let Ok(Some((connection, session))) = self.active_target() else {
            return true;
        };

        loop {
            if !transport.has_capacity() {
                self.schedule_write_retry(&transport);

                return false;
            }

            let next = self.deferred_frames.borrow_mut().pop_front();
            let Some(frame) = next else {
                return true;
            };
            let _ = transport.write(
                Self::create_route(Some(connection)),
                self.settings.bundle,
                session.minor(),
                self.settings.max_message,
                |frames| frame.write(frames),
            );

            if self.deferred_frames.borrow().is_empty() {
                return true;
            }
        }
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
