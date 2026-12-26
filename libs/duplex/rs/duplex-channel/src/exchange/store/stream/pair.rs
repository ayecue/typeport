use std::task::{Context, Poll, Waker};

use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use super::{InputHandle, OutputHandle, ReceiveWindow};
use crate::exchange::Event;

pub(crate) const MESSAGE_STREAM: usize = 0;
pub(crate) const RESPONSE_STREAM: usize = 1;

pub(crate) struct StreamPair {
    pub(crate) remote_type_id: u32,
    pub(crate) items: [u32; 2],
    pub(crate) input: Option<InputHandle>,
    pub(crate) output: Option<OutputHandle>,
}

impl StreamPair {
    pub(crate) fn create(
        remote_type_id: u32,
        input: Option<ReceiveWindow>,
        output: Option<u32>,
    ) -> Option<Box<Self>> {
        if input.is_none() && output.is_none() {
            return None;
        }

        Some(Box::new(Self {
            remote_type_id,
            items: [0; 2],
            input: input.map(InputHandle::new),
            output: output.map(OutputHandle::new),
        }))
    }

    pub(in crate::exchange::store) fn grant_output_credit(&mut self, count: u32) -> Option<Waker> {
        self.output.as_mut().and_then(|output| output.grant(count))
    }

    pub(in crate::exchange::store) fn start_input(&mut self) -> Option<u32> {
        self.input.as_mut()?.start()
    }

    pub(in crate::exchange::store) fn poll_input_event(
        &mut self,
        context: &mut Context<'_>,
    ) -> Poll<(Event, Option<u32>)> {
        let Some(input) = self.input.as_mut() else {
            return Poll::Ready((
                Event::Error(Error::ChannelEnd(ErrorCode::ClosedChannel)),
                None,
            ));
        };
        let Poll::Ready(event) = input.poll(context) else {
            return Poll::Pending;
        };
        let credit = match event {
            Event::Item(_) => input.consume_item(),
            _ => None,
        };

        Poll::Ready((event, credit))
    }

    pub(in crate::exchange::store) fn poll_output(
        &mut self,
        context: &mut Context<'_>,
        poll: fn(&mut OutputHandle, &mut Context<'_>) -> Poll<Result<(), Error>>,
    ) -> Poll<Result<(), Error>> {
        let output = self
            .output
            .as_mut()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        poll(output, context)
    }

    pub(in crate::exchange::store) fn take_all_credit(&mut self) -> Result<u32, Error> {
        self.output
            .as_mut()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?
            .take_all()
    }
}
