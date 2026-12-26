use std::task::{Context, Poll, ready};

use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, MessageRequirementTable, Peer};
use duplex_transport::{Driver, Error};

use super::ResponseSender;
use crate::channel::dispatch::DeadlineTimer;
use crate::channel::output::FrameOptions;
use crate::channel::session::Session;
use crate::keys::EntryId;

pub(super) struct ResponseTarget {
    pub(super) exchange_id: u32,
    pub(super) type_id: u32,
    pub(super) connection: ConnectionId,
    pub(super) requirements: &'static MessageRequirementTable,
    pub(super) item_count: u32,
}

impl<'a, P: Peer, D: Driver> ResponseSender<'a, P, D> {
    pub(in crate::channel) fn find_inbound_requirements(
        type_id: u32,
    ) -> &'static MessageRequirementTable {
        <P::Remote as Peer>::SEND_REQUIREMENTS
            .get(type_id as usize)
            .copied()
            .unwrap_or(&MessageRequirementTable::NONE)
    }

    pub(super) fn find_response_target(
        &self,
        id: EntryId,
        refresh: bool,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(ResponseTarget, Session), Error>> {
        let (exchange_id, type_id, connection, item_count) = ready!(
            self.exchange
                .store
                .streams()
                .acquire_response_target(id, context, |type_id| {
                    refresh
                        .then(|| {
                            DeadlineTimer::<D>::compute_deadline::<P>(
                                self.exchange.transport,
                                self.exchange.settings,
                                type_id,
                            )
                        })
                        .flatten()
                })
        )?;
        let target = ResponseTarget {
            exchange_id,
            type_id,
            connection,
            requirements: Self::find_inbound_requirements(type_id),
            item_count,
        };
        let session = self
            .exchange
            .lifecycle
            .find_session(target.connection)
            .ok_or(Error::ChannelEnd(ErrorCode::ConnectionLoss))?;

        Poll::Ready(Ok((target, session)))
    }

    pub(super) fn create_frame_options(
        &self,
        target: &ResponseTarget,
        session: &Session,
    ) -> FrameOptions {
        FrameOptions {
            connection: target.connection,
            bundle: self.exchange.settings.bundle,
            minor: session.minor(),
        }
    }
}
