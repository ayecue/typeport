use std::rc::Rc;

use duplex_transport_http::{
    DownstreamMode, Mode, Records, RequestHeaders, TRANSPORT_HEADER, TransportClaim, TransportId,
};
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode};
use tokio::task;
use typecast_stream::Record;

use crate::ResponseBody;
use crate::server::Server;
use crate::session::Session;

const MOST_TURNS_TO_RESPOND: usize = 4;

struct InitialPost<'a, M: DownstreamMode> {
    server: &'a Server<M>,
    id: Option<TransportId>,
}

impl<M: DownstreamMode> Drop for InitialPost<'_, M> {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            let entry = self.server.clients.borrow_mut().remove(&id);

            if let Some(entry) = entry {
                entry.client.disconnect();
            }
        }
    }
}

impl<M: DownstreamMode> Server<M> {
    pub(super) async fn post(
        &self,
        request: Request<Incoming>,
        client_request: RequestHeaders,
    ) -> Response<ResponseBody> {
        let named_client = match client_request.transport {
            TransportClaim::Nothing if client_request.last_batch == 0 => None,
            _ => match self.find_client(&client_request) {
                Ok(client) => Some(client),
                Err(status) => return Self::create_status_response(status),
            },
        };
        let body = match Limited::new(request.into_body(), self.options.max_body)
            .collect()
            .await
        {
            Ok(body) => body.to_bytes(),
            Err(error) if error.is::<http_body_util::LengthLimitError>() => {
                return Self::create_status_response(StatusCode::PAYLOAD_TOO_LARGE);
            }
            Err(_) => return Self::create_status_response(StatusCode::BAD_REQUEST),
        };
        let (client, new_transport_id) = match named_client {
            Some(client) => (client, None),
            None if !Self::validate_initial_post(&body) => {
                return Self::create_status_response(StatusCode::BAD_REQUEST);
            }
            None => match self.open() {
                Ok((id, client)) => (client, Some(id)),
                Err(status) => return Self::create_status_response(status),
            },
        };
        let mut initial = InitialPost {
            server: self,
            id: new_transport_id,
        };
        let mut response = self
            .post_batches(&client, &body, client_request.last_batch)
            .await;

        if response.status().is_success()
            && let Some(id) = initial.id.take()
        {
            response
                .headers_mut()
                .insert(TRANSPORT_HEADER, id.to_header());
        }

        response
    }

    fn validate_initial_post(mut body: &[u8]) -> bool {
        if body.is_empty() {
            return false;
        }

        while !body.is_empty() {
            if !matches!(Records::take(&mut body, Records::MAX_LENGTH), Ok(Some(batch)) if !batch.is_empty())
            {
                return false;
            }
        }

        true
    }

    pub(super) async fn post_batches(
        &self,
        client: &Session,
        body: &[u8],
        last_batch: u64,
    ) -> Response<ResponseBody> {
        let _post_guard = client.begin_post();

        client.rewind_last_batch(last_batch);
        if !body.is_empty() {
            client.wait_for_input().await;
        }

        if !client.is_connected() {
            return Self::create_status_response(StatusCode::SERVICE_UNAVAILABLE);
        }

        let prior_last_sequence = client.backlog().last_sequence();
        let batches = self.buffers.borrow_mut().copy(body);

        let mut remaining = batches.as_slice();

        while !remaining.is_empty() {
            let Ok(Some(record)) = Records::take(&mut remaining, Records::MAX_LENGTH) else {
                return Self::create_status_response(StatusCode::BAD_REQUEST);
            };

            if record.is_empty() {
                return Self::create_status_response(StatusCode::BAD_REQUEST);
            }

            let end = batches.range().end - remaining.len();

            client.receive(Record::new(
                Rc::clone(batches.buffer()),
                end - record.len()..end,
            ));
            if !remaining.is_empty() {
                client.wait_for_input().await;
            }

            if !client.is_connected() {
                return Self::create_status_response(StatusCode::SERVICE_UNAVAILABLE);
            }
        }

        if M::MODE != Mode::LongPoll {
            return Self::create_status_response(StatusCode::NO_CONTENT);
        }

        for _ in 0..MOST_TURNS_TO_RESPOND {
            task::yield_now().await;
            if !client.is_connected() {
                return Self::create_status_response(StatusCode::SERVICE_UNAVAILABLE);
            }

            if client.backlog().has_pending_records(prior_last_sequence) {
                break;
            }
        }

        Self::create_delivery_response(client, client.deliver_records(last_batch))
    }
}
