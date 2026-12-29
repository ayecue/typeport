use std::task::{Context, Poll, Waker};

use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use crate::exchange::Event;
use crate::exchange::store::entry::Entry;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::{OutboundState, QueuedMessage};
use crate::exchange::store::stream::{INITIAL_CREDIT, RESPONSE_STREAM};
use crate::exchange::store::views::{CancelState, ResponseAction};

impl Entry {
    pub(in crate::exchange::store) fn accepts_response(&self) -> bool {
        matches!(
            self.flow,
            Flow::Outbound(OutboundState::Response(_) | OutboundState::Cancellation(_))
        )
    }

    pub(in crate::exchange::store) fn dequeue_outbound(
        &mut self,
    ) -> Option<(u32, u32, QueuedMessage)> {
        let Flow::Outbound(outbound) = &mut self.flow else {
            return None;
        };
        let message = outbound.dequeue()?;

        Some((self.type_id, self.exchange_id, message))
    }

    pub(in crate::exchange::store) fn finish_dispatch(&mut self) -> Option<(bool, Option<Waker>)> {
        let Flow::Outbound(outbound) = &mut self.flow else {
            return None;
        };

        if !outbound.finish_dispatch() {
            return None;
        }

        let waker = self
            .output_mut()
            .and_then(|output| output.grant(INITIAL_CREDIT));
        let reads = self.has_input();

        Some((reads, waker))
    }

    pub(in crate::exchange::store) fn outbound_frame_target(&self) -> (u32, u32) {
        (self.type_id, self.count_items(RESPONSE_STREAM))
    }

    pub(in crate::exchange::store) fn deliver_outbound_response_segment(
        &mut self,
        is_start: bool,
        event: Event,
        count_item: bool,
        defer: bool,
    ) -> (ResponseAction, Option<Waker>) {
        if !matches!(self.flow, Flow::Outbound(OutboundState::Response(_))) {
            return (ResponseAction::Ignore, None);
        }

        if is_start {
            let waker = self.input_mut().and_then(|input| input.push(event));

            return (ResponseAction::CheckError, waker);
        }

        if count_item {
            self.count_item(RESPONSE_STREAM);
        }

        if defer {
            self.defer_response_item(event);

            (ResponseAction::EnqueueSettlement, None)
        } else {
            let waker = self.input_mut().and_then(|input| input.push(event));

            (ResponseAction::CheckError, waker)
        }
    }

    pub(in crate::exchange::store) fn deliver_outbound_response_items(
        &mut self,
        events: &mut dyn Iterator<Item = Event>,
        count_items: bool,
        defer: bool,
    ) -> (ResponseAction, usize, Option<Waker>) {
        if !matches!(self.flow, Flow::Outbound(OutboundState::Response(_))) {
            return (ResponseAction::Ignore, 0, None);
        }

        if defer {
            let mut enqueued = 0usize;

            for event in events {
                if count_items && matches!(event, Event::Item(_)) {
                    self.count_item(RESPONSE_STREAM);
                }

                self.defer_response_item(event);
                enqueued += 1;
            }

            return (
                if enqueued > 0 {
                    ResponseAction::EnqueueSettlement
                } else {
                    ResponseAction::Ignore
                },
                enqueued,
                None,
            );
        }

        let mut waker = None;

        for event in events {
            if count_items && matches!(event, Event::Item(_)) {
                self.count_item(RESPONSE_STREAM);
            }

            if let Some(next_waker) = self.input_mut().and_then(|input| input.push(event)) {
                waker = Some(next_waker);
            }
        }

        (ResponseAction::CheckError, 0, waker)
    }

    pub(in crate::exchange::store::entry) fn verify_request_output(&self) -> Result<(), Error> {
        match self.flow {
            Flow::Outbound(OutboundState::Dispatch(_) | OutboundState::Response(_)) => Ok(()),
            Flow::Outbound(OutboundState::Cancellation(_)) => {
                Err(Error::Rejection(ErrorCode::Cancellation))
            }
            _ => Err(Error::ChannelEnd(ErrorCode::ClosedChannel)),
        }
    }

    pub(in crate::exchange::store) fn outbound_cancel_state(&self) -> Option<CancelState> {
        match self.flow {
            Flow::Outbound(OutboundState::Queue(..)) => Some(CancelState::BeforeDispatch),
            Flow::Outbound(OutboundState::Dispatch(_) | OutboundState::Response(_)) => {
                Some(CancelState::InFlight)
            }
            _ => None,
        }
    }

    fn defer_response_item(&mut self, event: Event) {
        debug_assert!(matches!(
            self.flow,
            Flow::Outbound(OutboundState::Response(_))
        ));
        self.pending_events.push_back(event);
    }

    pub(in crate::exchange::store) fn deliver_response_item(
        &mut self,
    ) -> Option<(bool, Option<Waker>)> {
        let event = self.pending_events.pop_front()?;
        let has_error = matches!(event, Event::Error(_));
        let mut waker = None;

        if matches!(
            self.flow,
            Flow::Outbound(
                OutboundState::Response(_)
                    | OutboundState::Delivery(_)
                    | OutboundState::Cancellation(_)
            )
        ) && let Some(input) = self.input_mut()
        {
            waker = input.push(event);
        }

        Some((has_error, waker))
    }

    pub(in crate::exchange::store) fn poll_outcome(
        &mut self,
        context: &mut Context<'_>,
    ) -> Poll<Event> {
        match &mut self.flow {
            Flow::Outbound(outbound) => outbound.poll_outcome(context),
            _ => Poll::Ready(Event::Error(Error::ChannelEnd(ErrorCode::ClosedChannel))),
        }
    }
}
