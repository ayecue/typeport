use std::fmt::Debug;
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};

use duplex_core::definition::ErrorCode;
use duplex_transport::{DecodeFailure, Error};
use futures_core::Stream;

use super::FinalEvent;
use crate::codec::StreamCodec;
use crate::exchange::Event;
use crate::exchange::handles::OutgoingExchange;
use crate::exchange::handles::read::Reader;

pub struct ResponseStream<S, E, I, F: Debug = std::convert::Infallible> {
    reader: Reader,
    final_event: Option<FinalEvent>,
    codec: StreamCodec<S, E, I, F>,
}

impl<S, E, I, F: Debug> ResponseStream<S, E, I, F> {
    pub(crate) fn new(exchange: OutgoingExchange, codec: StreamCodec<S, E, I, F>) -> Self {
        Self {
            reader: Reader::new(exchange.channel, exchange.message),
            final_event: None,
            codec,
        }
    }

    pub async fn start(&mut self) -> Result<S, Error<F>> {
        loop {
            if let Some(final_event) = &self.final_event {
                return Err(final_event
                    .read_failure(self.codec.failure)
                    .unwrap_or_else(|| Error::Decode(DecodeFailure::ResponseStart)));
            }

            match poll_fn(|context| self.reader.poll_next(context)).await {
                Event::Start(body) => {
                    return body.decode(self.codec.start).map_err(Error::cast_failure);
                }
                Event::Item(_) => {
                    return Err(Error::Decode(DecodeFailure::ResponseItemOrder));
                }
                event => self.final_event = FinalEvent::from_event(event),
            }
        }
    }

    pub async fn next(&mut self) -> Option<Result<I, Error<F>>> {
        poll_fn(|context| self.poll_item(context)).await
    }

    pub async fn end(mut self) -> Result<E, Error<F>> {
        while self.next().await.is_some() {}

        self.final_event.as_ref().map_or(
            Err(Error::ChannelEnd(ErrorCode::ClosedChannel)),
            |final_event| final_event.read(self.codec.end, self.codec.failure),
        )
    }

    fn poll_item(&mut self, context: &mut Context<'_>) -> Poll<Option<Result<I, Error<F>>>> {
        if self.final_event.is_some() {
            return Poll::Ready(None);
        }

        loop {
            let Poll::Ready(event) = self.reader.poll_next(context) else {
                return Poll::Pending;
            };

            match event {
                Event::Start(_) => {}
                Event::Item(body) => {
                    return Poll::Ready(Some(
                        self.reader
                            .decode(&body, self.codec.item)
                            .map_err(Error::cast_failure),
                    ));
                }
                event => {
                    let Some(final_event) = FinalEvent::from_event(event) else {
                        continue;
                    };
                    let failure = final_event.read_failure(self.codec.failure);

                    self.final_event = Some(final_event);

                    return Poll::Ready(failure.map(Err));
                }
            }
        }
    }
}

impl<S, E, I, F: Debug> Stream for ResponseStream<S, E, I, F> {
    type Item = Result<I, Error<F>>;

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().poll_item(context)
    }
}

impl<S, E, I, F: Debug> Drop for ResponseStream<S, E, I, F> {
    fn drop(&mut self) {
        if !matches!(
            self.final_event,
            Some(FinalEvent::End(_) | FinalEvent::Failure(_))
        ) {
            self.reader.cancel();
        }
    }
}
