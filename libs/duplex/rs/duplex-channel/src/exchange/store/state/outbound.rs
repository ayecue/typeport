use std::task::{Context, Poll, Waker};

use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use super::{PendingSettlement, QueuedMessage};
use crate::exchange::Event;

pub(crate) enum OutboundState {
    Queue(QueuedMessage, Option<Waker>),
    Dispatch(Option<Waker>),
    Response(Option<Waker>),
    Delivery(PendingSettlement),
    Cancellation(Option<Event>),
    Outcome(Option<Event>),
}

impl OutboundState {
    pub(crate) fn into_waker(self) -> Option<Waker> {
        match self {
            Self::Queue(_, waker) | Self::Dispatch(waker) | Self::Response(waker) => waker,
            Self::Delivery(settlement) => settlement.waker,
            Self::Cancellation(_) | Self::Outcome(_) => None,
        }
    }

    pub(crate) fn finish_dispatch(&mut self) -> bool {
        let Self::Dispatch(waker) = self else {
            return false;
        };

        *self = Self::Response(waker.take());

        true
    }

    pub(crate) fn dequeue(&mut self) -> Option<QueuedMessage> {
        let Self::Queue(_, waker) = self else {
            return None;
        };
        let waker = waker.take();

        match std::mem::replace(self, Self::Dispatch(waker)) {
            Self::Queue(pending_body, _) => Some(pending_body),
            _ => None,
        }
    }

    pub(in crate::exchange::store) fn poll_outcome(
        &mut self,
        context: &mut Context<'_>,
    ) -> Poll<Event> {
        let closed_event = || Event::Error(Error::ChannelEnd(ErrorCode::ClosedChannel));

        match self {
            Self::Outcome(outcome) | Self::Cancellation(outcome) => {
                Poll::Ready(outcome.take().unwrap_or_else(closed_event))
            }
            Self::Queue(_, waker) | Self::Dispatch(waker) | Self::Response(waker) => {
                *waker = Some(context.waker().clone());

                Poll::Pending
            }
            Self::Delivery(settlement) if settlement.cancellation => {
                Poll::Ready(settlement.outcome.take().unwrap_or_else(closed_event))
            }
            Self::Delivery(settlement) => {
                settlement.waker = Some(context.waker().clone());

                Poll::Pending
            }
        }
    }
}
