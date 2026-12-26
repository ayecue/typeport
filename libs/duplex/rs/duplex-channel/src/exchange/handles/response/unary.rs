use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use duplex_transport::frame::MessageSegment;

use super::ResponseState;
use crate::codec::ValueCodec;
use crate::exchange::handles::IncomingExchange;

pub struct Responder<R, F = std::convert::Infallible> {
    response_state: ResponseState,
    response: ValueCodec<R>,
    failure: ValueCodec<F>,
}

impl<R, F> Responder<R, F> {
    pub(crate) fn new(
        exchange: &IncomingExchange,
        response: ValueCodec<R>,
        failure: ValueCodec<F>,
    ) -> Self {
        Self {
            response_state: ResponseState::new(exchange),
            response,
            failure,
        }
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.response_state.is_complete()
    }

    /// Calls `build` only when capacity is available. Cancellation during the wait skips `build`.
    /// The builder must not write to this transport.
    pub async fn respond_with(mut self, build: impl FnOnce() -> R) -> Result<(), Error> {
        self.response_state.wait_for_capacity().await?;

        self.response_state.finish_response(
            MessageSegment::ResponseEnd,
            &self.response.encode_payload(&build()),
        )
    }

    /// The capacity and cancellation rules of [`Self::respond_with`] also apply here.
    pub async fn fail_with(mut self, build: impl FnOnce() -> F) -> Result<(), Error> {
        self.response_state.wait_for_capacity().await?;

        self.response_state.finish_response(
            MessageSegment::Failure,
            &self.failure.encode_payload(&build()),
        )
    }

    /// The exchange retains `response` during backpressure. Use [`Self::respond_with`] to defer allocation.
    pub fn respond(self, response: R)
    where
        R: 'static,
    {
        self.response_state
            .submit_response(MessageSegment::ResponseEnd, self.response, response);
    }

    pub fn fail(self, failure: F)
    where
        F: 'static,
    {
        self.response_state
            .submit_response(MessageSegment::Failure, self.failure, failure);
    }

    pub(crate) fn reject(mut self, code: ErrorCode) {
        self.response_state.reject(code);
    }
}
