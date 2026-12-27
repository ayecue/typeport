use std::future::poll_fn;
use std::rc::Weak;
use std::task::Poll;

use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use duplex_transport::frame::MessageSegment;

use crate::codec::{Payload, ValueCodec};
use crate::exchange::handles::{ExchangeRef, IncomingExchange, Release};

pub(in crate::exchange::handles) struct ResponseState {
    message: ExchangeRef,
    is_final: bool,
}

impl ResponseState {
    pub(in crate::exchange::handles) fn new(exchange: &IncomingExchange) -> Self {
        Self {
            message: ExchangeRef::new(
                Weak::clone(&exchange.channel),
                exchange.message,
                Release::Message,
            ),
            is_final: false,
        }
    }

    pub(in crate::exchange::handles) fn is_complete(&self) -> bool {
        self.is_final
            || self
                .message
                .query_lifetime(|channel, id| channel.is_complete(id))
                .unwrap_or(true)
    }

    pub(super) fn write_segment(
        &self,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        if self.is_final {
            return Err(Error::ChannelEnd(ErrorCode::ClosedChannel));
        }

        self.message
            .try_response(|channel, id| channel.respond(id, segment, value))
    }

    pub(in crate::exchange::handles) fn write_item<T>(
        &self,
        codec: &ValueCodec<T>,
        value: &T,
    ) -> impl Future<Output = Result<(), Error>> {
        self.message.wait_for_output(move |channel, id, context| {
            if self.is_final {
                return Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ClosedChannel)));
            }

            channel.poll_response_item(id, &codec.encode_payload(value), context)
        })
    }

    pub(super) async fn wait_for_capacity(&self) -> Result<(), Error> {
        poll_fn(|context| {
            self.message.poll_response(
                |channel, id| channel.poll_response_capacity(id, context),
                Err,
            )
        })
        .await
    }

    pub(super) fn finish_response(
        &mut self,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        if std::mem::replace(&mut self.is_final, true) {
            return Err(Error::ChannelEnd(ErrorCode::ClosedChannel));
        }

        let result = self
            .message
            .try_response(|channel, id| channel.finish_response(id, segment, value));

        self.message.disarm_release();

        result
    }

    pub(super) fn reject(&mut self, code: ErrorCode) {
        if !std::mem::replace(&mut self.is_final, true) {
            self.message
                .run_response(|channel, id| channel.reject(id, code.into()));
            self.message.disarm_release();
        }
    }

    pub(in crate::exchange::handles) fn submit_response<T: 'static>(
        mut self,
        segment: MessageSegment,
        codec: ValueCodec<T>,
        value: T,
    ) {
        let Some(channel) = self.message.upgrade() else {
            return;
        };
        let id = self.message.id();

        if channel.is_complete(id) {
            return;
        }

        if channel.prepare_response_write(id) {
            let _ = self.finish_response(segment, &codec.encode_payload(&value));
        } else {
            channel.defer_response(
                id,
                Box::new(move || {
                    if !self.is_complete() {
                        let _ = self.finish_response(segment, &codec.encode_payload(&value));
                    }
                }),
            );
        }
    }
}

impl Drop for ResponseState {
    fn drop(&mut self) {
        self.reject(ErrorCode::DroppedMessage);
    }
}
