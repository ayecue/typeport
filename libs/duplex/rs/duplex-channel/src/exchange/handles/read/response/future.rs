use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use duplex_transport::{DecodeFailure, Error};

use super::FinalEvent;
use crate::codec::ValueCodec;
use crate::exchange::Event;
use crate::exchange::handles::{ExchangeRef, OutgoingExchange, Release};

pub struct PendingResponse<R, F: Debug = std::convert::Infallible> {
    message: ExchangeRef,
    is_complete: bool,
    response: ValueCodec<R>,
    failure: ValueCodec<F>,
}

impl<R, F: Debug> PendingResponse<R, F> {
    pub(crate) fn new(
        exchange: OutgoingExchange,
        response: ValueCodec<R>,
        failure: ValueCodec<F>,
    ) -> Self {
        Self {
            message: ExchangeRef::new(exchange.channel, exchange.message, Release::Message),
            is_complete: false,
            response,
            failure,
        }
    }
}

impl<R, F: Debug> Future for PendingResponse<R, F> {
    type Output = Result<R, Error<F>>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let Poll::Ready(event) = this.message.poll_input(
            |channel, id| channel.poll_outcome(id, context),
            Event::Error,
        ) else {
            return Poll::Pending;
        };

        this.is_complete = true;
        this.message.disarm_release();

        Poll::Ready(match FinalEvent::from_event(event) {
            Some(final_event) => final_event.read(this.response, this.failure),
            None => Err(Error::Decode(DecodeFailure::ResponseEnd)),
        })
    }
}

impl<R, F: Debug> Drop for PendingResponse<R, F> {
    fn drop(&mut self) {
        if !self.is_complete {
            self.message
                .run_lifetime(|channel, id| channel.cancel_message(id));
        }
    }
}
