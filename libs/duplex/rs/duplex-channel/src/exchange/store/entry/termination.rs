use duplex_transport::Error;

use super::settlement::Settlement;
use super::{Entry, EntryWakerSet};
use crate::exchange::Event;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::{InboundState, OutboundState};

impl Entry {
    pub(in crate::exchange::store) fn release_on_end(&mut self, reason: &Error) -> EntryWakerSet {
        match self.flow {
            Flow::Outbound(OutboundState::Outcome(_)) | Flow::Notification(_) => {
                EntryWakerSet::default()
            }
            Flow::Outbound(OutboundState::Cancellation(_)) => self
                .settlement()
                .handle_event(Event::Error(reason.clone()), reason),
            Flow::Outbound(_) => self.settlement().fail_stream_and_emit(reason, false),
            Flow::Inbound(InboundState::Complete) => EntryWakerSet::default(),
            Flow::Inbound(_) => self.fail(reason),
        }
    }

    fn fail_stream(&mut self, error: &Error) -> EntryWakerSet {
        let mut wakeups = EntryWakerSet::default();

        if let Some(input) = self.input_mut() {
            wakeups.input = input.push(Event::Error(error.clone()));
        }

        if let Some(output) = self.output_mut() {
            wakeups.output = output.fail(error.clone());
        }

        wakeups
    }

    pub(in crate::exchange::store) fn fail(&mut self, error: &Error) -> EntryWakerSet {
        let wakeups = self.fail_stream(error);

        self.flow = Flow::Inbound(InboundState::Complete);

        wakeups
    }

    pub(in crate::exchange::store) fn settlement(&mut self) -> Settlement<'_> {
        Settlement::new(&mut self.flow, self.streams.as_deref_mut())
    }

    pub(in crate::exchange::store) fn is_removable(&self) -> bool {
        self.refs == 0
            && matches!(
                self.flow,
                Flow::Inbound(InboundState::Complete) | Flow::Outbound(OutboundState::Outcome(_))
            )
    }
}
