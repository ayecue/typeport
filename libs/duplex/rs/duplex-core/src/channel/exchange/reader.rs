use std::fmt::Debug;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_core::Stream;

use super::io::{IncomingExchange, MessageRef, OutgoingExchange, Release};
use crate::channel::message::{Body, Event};
use crate::codec::{StreamCodec, ValueCodec};
use crate::definition::ErrorCode;
use crate::error::{DecodeFailure, Error};
use crate::frame::Rejection;

enum FinalEvent {
    End(Body),
    Failure(Body),
    Error(Error),
}

impl FinalEvent {
    fn from_event(event: Event) -> Option<Self> {
        match event {
            Event::End(body) => Some(Self::End(body)),
            Event::Failure(body) => Some(Self::Failure(body)),
            Event::Error(error) => Some(Self::Error(error)),
            Event::Start(_) | Event::Item(_) => None,
        }
    }

    fn read<V, F: Debug>(
        &self,
        value: ValueCodec<V>,
        failure: ValueCodec<F>,
    ) -> Result<V, Error<F>> {
        match (self, self.read_failure(failure)) {
            (_, Some(failure)) => Err(failure),
            (Self::End(body), None) => body.decode(value).map_err(Error::cast_failure),
            _ => unreachable!("only an end is no failure"),
        }
    }

    fn read_failure<F: Debug>(&self, codec: ValueCodec<F>) -> Option<Error<F>> {
        match self {
            Self::End(_) => None,
            Self::Failure(body) => Some(match body.decode(codec) {
                Ok(failure) => Error::Failure(failure),
                Err(error) => error.cast_failure(),
            }),
            Self::Error(error) => Some(error.clone().cast_failure()),
        }
    }
}

struct Reader(MessageRef);

impl Reader {
    fn new(channel: std::rc::Weak<dyn super::io::ChannelIo>, id: crate::keys::EntryId) -> Self {
        Self(MessageRef::new(channel, id, Release::Input))
    }

    fn poll_next(&self, context: &mut Context<'_>) -> Poll<Event> {
        self.0
            .poll(|channel, id| channel.poll_event(id, context), Event::Error)
    }

    fn cancel(&self) {
        self.0.run(|channel, id| channel.cancel_message(id));
    }

    fn decode<T>(&self, body: &Body, codec: ValueCodec<T>) -> Result<T, Error> {
        let value = body.decode(codec);

        if let Err(error) = &value {
            self.0
                .run(|channel, id| channel.fail_input(id, Rejection::from_error(error)));
        }

        value
    }
}

pub struct PendingResponse<R, F: Debug = std::convert::Infallible> {
    message: MessageRef,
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
            message: MessageRef::new(exchange.channel, exchange.message, Release::Message),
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
        let Poll::Ready(event) = this.message.poll(
            |channel, id| channel.poll_outcome(id, context),
            Event::Error,
        ) else {
            return Poll::Pending;
        };

        this.is_complete = true;
        this.message.release();

        Poll::Ready(match FinalEvent::from_event(event) {
            Some(final_event) => final_event.read(this.response, this.failure),
            None => Err(Error::Decode(DecodeFailure::ResponseEnd)),
        })
    }
}

impl<R, F: Debug> Drop for PendingResponse<R, F> {
    fn drop(&mut self) {
        if !self.is_complete {
            self.message.run(|channel, id| channel.cancel_message(id));
        }
    }
}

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

pub struct IncomingStream<E, I> {
    reader: Reader,
    result: Option<Result<Body, Error>>,
    end: ValueCodec<E>,
    item: ValueCodec<I>,
}

impl<E, I> IncomingStream<E, I> {
    pub(crate) fn new(
        exchange: &IncomingExchange,
        end: ValueCodec<E>,
        item: ValueCodec<I>,
    ) -> Self {
        Self {
            reader: Reader::new(std::rc::Weak::clone(&exchange.channel), exchange.message),
            result: None,
            end,
            item,
        }
    }

    pub async fn next(&mut self) -> Option<Result<I, Error>> {
        poll_fn(|context| self.poll_item(context)).await
    }

    pub async fn end(mut self) -> Result<E, Error> {
        while self.next().await.is_some() {}

        match self.result.take() {
            Some(Ok(body)) => body.decode(self.end),
            Some(Err(error)) => Err(error),
            None => Err(Error::ChannelEnd(ErrorCode::ClosedChannel)),
        }
    }

    fn poll_item(&mut self, context: &mut Context<'_>) -> Poll<Option<Result<I, Error>>> {
        if self.result.is_some() {
            return Poll::Ready(None);
        }

        loop {
            let Poll::Ready(event) = self.reader.poll_next(context) else {
                return Poll::Pending;
            };

            match event {
                Event::Item(body) => {
                    return Poll::Ready(Some(self.reader.decode(&body, self.item)));
                }
                Event::End(body) => {
                    self.result = Some(Ok(body));

                    return Poll::Ready(None);
                }
                Event::Error(error) => {
                    self.result = Some(Err(error.clone()));

                    return Poll::Ready(Some(Err(error)));
                }
                Event::Start(_) | Event::Failure(_) => {}
            }
        }
    }
}

impl<E, I> Stream for IncomingStream<E, I> {
    type Item = Result<I, Error>;

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().poll_item(context)
    }
}
