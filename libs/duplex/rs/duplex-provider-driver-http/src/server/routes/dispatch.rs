use std::convert::Infallible;
use std::rc::Rc;

use bytes::Bytes;
use duplex_transport_http::{BATCHES, DownstreamMode, Mode, RequestHeaders, TransportClaim};
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};

use crate::ResponseBody;
use crate::server::Server;
use crate::session::{Backlog, Session};

enum Route {
    Post,
    Poll,
    Events,
    Stream,
    Unknown,
}

impl<M: DownstreamMode> Server<M> {
    pub(crate) async fn handle(
        self: Rc<Self>,
        request: Request<Incoming>,
    ) -> Result<Response<ResponseBody>, Infallible> {
        let preflight = request.method() == Method::OPTIONS;
        let mut response = if preflight {
            Self::create_status_response(StatusCode::NO_CONTENT)
        } else {
            self.route(request).await
        };

        response
            .headers_mut()
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store, no-transform"));
        self.cors.apply(&mut response, preflight);

        Ok(response)
    }

    async fn route(&self, request: Request<Incoming>) -> Response<ResponseBody> {
        let client = RequestHeaders::parse(request.headers());

        match self.resolve_route(&request) {
            Route::Post => self.post(request, client).await,
            Route::Poll => self.poll(client).await,
            Route::Events => self.serve_events(client),
            Route::Stream => self.serve_stream(client),
            Route::Unknown => Self::create_status_response(StatusCode::NOT_FOUND),
        }
    }

    fn resolve_route(&self, request: &Request<Incoming>) -> Route {
        let path = request.uri().path();
        let base_path = self.options.path.as_str();
        let sub_path = path.strip_prefix(base_path.trim_end_matches('/'));

        match (request.method(), M::MODE) {
            (&Method::POST, _) if path == base_path => Route::Post,
            (&Method::GET, Mode::LongPoll) if path == base_path => Route::Poll,
            (&Method::GET, Mode::EventStream) if sub_path == Some(M::MODE.suffix()) => {
                Route::Events
            }
            (&Method::GET, Mode::ByteStream) if sub_path == Some(M::MODE.suffix()) => Route::Stream,
            _ => Route::Unknown,
        }
    }

    pub(super) async fn poll(&self, request: RequestHeaders) -> Response<ResponseBody> {
        let client = match self.find_client(&request) {
            Ok(client) => client,
            Err(status) => return Self::create_status_response(status),
        };
        let sequence_cursor = client
            .poll_records(request.last_batch, self.options.poll_timeout)
            .await;

        if !client.is_connected() {
            return Self::create_status_response(StatusCode::SERVICE_UNAVAILABLE);
        }

        client.note_request();

        let response = Self::collect_records(&client.backlog(), sequence_cursor);

        let records = response.map(|(records, last)| {
            client.record_handoff(last);

            records
        });

        Self::create_delivery_response(&client, records)
    }

    pub(super) fn collect_records(backlog: &Backlog, last_batch: u64) -> Option<(Bytes, u64)> {
        let (records, last_sequence) = backlog.collect_records(last_batch)?;

        Some((Bytes::copy_from_slice(records), last_sequence))
    }

    pub(super) fn find_client(&self, request: &RequestHeaders) -> Result<Rc<Session>, StatusCode> {
        let TransportClaim::Transport(id) = request.transport else {
            return Err(StatusCode::BAD_REQUEST);
        };
        let client = self.find(id).ok_or(StatusCode::NOT_FOUND)?;

        if request.has_acknowledgement && client.is_connected() {
            if request.last_batch > client.backlog().last_sequence() {
                return Err(StatusCode::BAD_REQUEST);
            }

            client.acknowledge(request.last_batch);
        }

        client
            .is_connected()
            .then_some(client)
            .ok_or(StatusCode::SERVICE_UNAVAILABLE)
    }

    pub(super) fn create_delivery_response(
        client: &Session,
        records: Option<Bytes>,
    ) -> Response<ResponseBody> {
        // Returning capacity can synchronously trigger another submission and overload.
        if !client.is_connected() {
            return Self::create_status_response(StatusCode::SERVICE_UNAVAILABLE);
        }

        let Some(records) = records else {
            return Self::create_status_response(StatusCode::NO_CONTENT);
        };
        let mut response = Response::new(ResponseBody::create_full(records));

        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(BATCHES));

        response
    }

    pub(super) fn create_status_response(status: StatusCode) -> Response<ResponseBody> {
        let mut response = Response::new(ResponseBody::create_empty());

        *response.status_mut() = status;

        response
    }
}
