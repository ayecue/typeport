use std::task::Waker;

use duplex_transport::Error;

use super::EntryWakerSet;
use crate::exchange::Event;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::{OutboundState, PendingSettlement};
use crate::exchange::store::stream::StreamPair;

pub(in crate::exchange::store) struct Settlement<'a> {
    flow: &'a mut Flow,
    streams: Option<&'a mut StreamPair>,
}

impl<'a> Settlement<'a> {
    pub(super) fn new(flow: &'a mut Flow, streams: Option<&'a mut StreamPair>) -> Self {
        Self { flow, streams }
    }

    pub(in crate::exchange::store) fn receive_response(
        &mut self,
        event: Event,
        stream_error: &Error,
    ) -> bool {
        let Flow::Outbound(outbound) = self.flow else {
            return false;
        };
        let (waker, cancellation, outcome) =
            match std::mem::replace(outbound, OutboundState::Outcome(None)) {
                OutboundState::Response(waker) => (waker, false, None),
                OutboundState::Cancellation(outcome) => (None, true, outcome),
                other => {
                    *outbound = other;

                    return false;
                }
            };

        *outbound = OutboundState::Delivery(PendingSettlement {
            event,
            stream_error: stream_error.clone(),
            waker,
            cancellation,
            outcome,
        });

        true
    }

    pub(in crate::exchange::store) fn deliver_response(&mut self) -> EntryWakerSet {
        let Flow::Outbound(OutboundState::Delivery(_)) = &*self.flow else {
            return EntryWakerSet::default();
        };
        let Flow::Outbound(OutboundState::Delivery(settlement)) =
            std::mem::replace(self.flow, Flow::Outbound(OutboundState::Outcome(None)))
        else {
            unreachable!()
        };

        let mut wakeups = EntryWakerSet::default();

        if let Some(output) = self
            .streams
            .as_deref_mut()
            .and_then(|pair| pair.output.as_mut())
        {
            wakeups.output = output.fail(settlement.stream_error);
        }

        if settlement.cancellation {
            self.emit(settlement.outcome, None, &mut wakeups);
        } else {
            self.emit(Some(settlement.event), settlement.waker, &mut wakeups);
        }

        wakeups
    }

    pub(in crate::exchange::store) fn handle_event(
        &mut self,
        event: Event,
        stream_error: &Error,
    ) -> EntryWakerSet {
        let mut wakeups = EntryWakerSet::default();

        if let Some(output) = self
            .streams
            .as_deref_mut()
            .and_then(|pair| pair.output.as_mut())
        {
            wakeups.output = output.fail(stream_error.clone());
        }

        match std::mem::replace(self.flow, Flow::Outbound(OutboundState::Outcome(None))) {
            Flow::Outbound(OutboundState::Cancellation(outcome)) => {
                self.emit(outcome, None, &mut wakeups);
            }
            Flow::Outbound(outbound_state) => {
                self.emit(Some(event), outbound_state.into_waker(), &mut wakeups);
            }
            _ => {}
        }

        wakeups
    }

    pub(in crate::exchange::store) fn fail_stream_and_emit(
        &mut self,
        error: &Error,
        waits: bool,
    ) -> EntryWakerSet {
        let mut wakeups = EntryWakerSet::default();

        if let Some(output) = self
            .streams
            .as_deref_mut()
            .and_then(|pair| pair.output.as_mut())
        {
            wakeups.output = output.fail(error.clone());
        }

        let waker = match std::mem::replace(self.flow, Flow::Outbound(OutboundState::Outcome(None)))
        {
            Flow::Outbound(outbound_state) => outbound_state.into_waker(),
            _ => None,
        };
        let outcome = Some(Event::Error(error.clone()));

        if !waits {
            self.emit(outcome, waker, &mut wakeups);

            return wakeups;
        }

        let outcome = match self
            .streams
            .as_deref_mut()
            .and_then(|pair| pair.input.as_mut())
        {
            Some(input) => {
                wakeups.input = input.push(Event::Error(error.clone()));

                None
            }
            None => outcome,
        };

        *self.flow = Flow::Outbound(OutboundState::Cancellation(outcome));
        wakeups.outcome = waker;

        wakeups
    }

    fn emit(&mut self, outcome: Option<Event>, waker: Option<Waker>, wakeups: &mut EntryWakerSet) {
        match (
            self.streams
                .as_deref_mut()
                .and_then(|pair| pair.input.as_mut()),
            outcome,
        ) {
            (Some(input), Some(event)) => wakeups.input = input.push(event),
            (None, outcome) => *self.flow = Flow::Outbound(OutboundState::Outcome(outcome)),
            (Some(_), None) => {}
        }

        wakeups.outcome = waker;
    }
}
