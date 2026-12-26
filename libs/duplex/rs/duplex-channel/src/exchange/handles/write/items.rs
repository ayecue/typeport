use std::borrow::Borrow;

use duplex_transport::Error;
use duplex_transport::frame::MessageSegment;

use super::Writer;
use crate::codec::ValueCodec;
use crate::exchange::handles::response::ResponseState;

pub struct ItemWriter<E, I, F = std::convert::Infallible> {
    response_state: ResponseState,
    response: Writer,
    failure: Option<Error>,
    end: ValueCodec<E>,
    item: ValueCodec<I>,
    fail: ValueCodec<F>,
}

impl<E, I, F> ItemWriter<E, I, F> {
    pub(in crate::exchange::handles) fn new(
        response_state: ResponseState,
        response: Writer,
        failure: Option<Error>,
        end: ValueCodec<E>,
        item: ValueCodec<I>,
        fail: ValueCodec<F>,
    ) -> Self {
        Self {
            response_state,
            response,
            failure,
            end,
            item,
            fail,
        }
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.response_state.is_complete()
    }

    pub async fn send(&mut self, item: I) -> Result<(), Error> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }

        let result = self
            .response_state
            .write_item(&self.item.encode_payload(&item))
            .await;

        if let Err(error) = &result {
            self.failure = Some(error.clone());
        }

        result
    }

    pub async fn send_all<T: Borrow<I>>(
        &mut self,
        items: impl IntoIterator<Item = T>,
    ) -> Result<(), Error> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }

        let result = self.response.write_all(items, self.item).await;

        if let Err(error) = &result {
            self.failure = Some(error.clone());
        }

        result
    }

    pub fn end(self, end: E)
    where
        E: 'static,
    {
        self.response_state
            .submit_response(MessageSegment::ResponseEnd, self.end, end);
    }

    pub fn fail(self, failure: F)
    where
        F: 'static,
    {
        self.response_state
            .submit_response(MessageSegment::Failure, self.fail, failure);
    }
}

impl<I, F> ItemWriter<(), I, F> {
    pub fn finish(self) {
        self.end(());
    }
}
