use std::future::poll_fn;
use std::pin::Pin;
use std::rc::Weak;
use std::task::{Context, Poll};

use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use futures_core::Stream;

use super::Reader;
use crate::codec::{Body, ValueCodec};
use crate::exchange::Event;
use crate::exchange::handles::IncomingExchange;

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
            reader: Reader::new(Weak::clone(&exchange.channel), exchange.message),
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
