use std::convert::Infallible;
use std::fmt::Write;
use std::rc::Rc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use tokio::sync::mpsc;
use tokio::task;
use typecast_binary::LengthEnvelope;
use typecast_stream::RecordStream;

use super::Server;
use crate::client::{Backlog, Client, ClientRequest, TRANSPORT_HEADER, TransportClaim};
use crate::downstream::{DownstreamMode, Mode, ResponseBody};

const EVENTS: &str = "/events";
const STREAM: &str = "/stream";
const EVENT_STREAM: &str = "text/event-stream";
const BATCHES: &str = "application/octet-stream";
const EVENTS_PREAMBLE: &str = ": open\n\n";
const EVENTS_HEARTBEAT: &str = ": alive\n\n";
const STREAM_HEARTBEAT: &[u8] = &[0];
const MOST_TURNS_TO_RESPOND: usize = 4;

enum Route {
    Post,
    Poll,
    Events,
    Stream,
    Unknown,
}

struct StreamFormat {
    preamble: Option<&'static [u8]>,
    collect_records: fn(&Backlog, u64) -> Option<(Bytes, u64)>,
    heartbeat: &'static [u8],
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

        self.cors.apply(&mut response, preflight);

        Ok(response)
    }

    async fn route(&self, request: Request<Incoming>) -> Response<ResponseBody> {
        let client = ClientRequest::parse(request.headers());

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
        let sub_path = path.strip_prefix(base_path);

        match (request.method(), M::MODE) {
            (&Method::POST, _) if path == base_path => Route::Post,
            (&Method::GET, Mode::LongPoll) if path == base_path => Route::Poll,
            (&Method::GET, Mode::EventStream) if sub_path == Some(EVENTS) => Route::Events,
            (&Method::GET, Mode::ByteStream) if sub_path == Some(STREAM) => Route::Stream,
            _ => Route::Unknown,
        }
    }

    async fn post(
        &self,
        request: Request<Incoming>,
        client_request: ClientRequest,
    ) -> Response<ResponseBody> {
        let named_client = match client_request.transport {
            TransportClaim::Nothing => None,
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
            Err(_) => return Self::create_status_response(StatusCode::PAYLOAD_TOO_LARGE),
        };
        let (client, new_transport_id) = match named_client {
            Some(client) => (client, None),
            None if body.is_empty() => {
                return Self::create_status_response(StatusCode::BAD_REQUEST);
            }
            None => match self.open() {
                Ok((id, client)) => (client, Some(id)),
                Err(status) => return Self::create_status_response(status),
            },
        };
        let mut response = self
            .post_batches(&client, &body, client_request.last_batch)
            .await;

        if let Some(id) = new_transport_id {
            response
                .headers_mut()
                .insert(TRANSPORT_HEADER, id.to_header());
        }

        response
    }

    async fn post_batches(
        &self,
        client: &Client,
        body: &[u8],
        last_batch: u64,
    ) -> Response<ResponseBody> {
        let _post_guard = client.begin_post();

        client.rewind_last_batch(last_batch);
        client.read_gate.wait().await;

        let prior_last_sequence = client.backlog().last_sequence();
        let batches = self.buffers.borrow_mut().copy(body);

        if RecordStream::<LengthEnvelope>::split(
            &batches,
            RecordStream::<LengthEnvelope>::DEFAULT_MAX_RECORD_BYTES,
            |batch| client.receive(batch),
        )
        .is_err()
        {
            return Self::create_status_response(StatusCode::BAD_REQUEST);
        }

        if M::MODE != Mode::LongPoll {
            return Self::create_status_response(StatusCode::NO_CONTENT);
        }

        for _ in 0..MOST_TURNS_TO_RESPOND {
            task::yield_now().await;
            if client.backlog().has_pending_records(prior_last_sequence) {
                break;
            }
        }

        match client.deliver_records(last_batch) {
            Some(records) => Self::create_batch_response(records),
            None => Self::create_status_response(StatusCode::NO_CONTENT),
        }
    }

    async fn poll(&self, request: ClientRequest) -> Response<ResponseBody> {
        let client = match self.find_client(&request) {
            Ok(client) => client,
            Err(status) => return Self::create_status_response(status),
        };
        let sequence_cursor = client
            .poll_records(request.last_batch, self.options.poll_timeout)
            .await;

        client.note_request();

        match Self::collect_records(&client.backlog(), sequence_cursor) {
            Some((records, _)) => Self::create_batch_response(records),
            None => Self::create_status_response(StatusCode::NO_CONTENT),
        }
    }

    fn serve_events(&self, request: ClientRequest) -> Response<ResponseBody> {
        let format = StreamFormat {
            preamble: Some(EVENTS_PREAMBLE.as_bytes()),
            collect_records: Self::collect_events,
            heartbeat: EVENTS_HEARTBEAT.as_bytes(),
        };

        self.create_stream_response(&request, format, EVENT_STREAM, "no-cache")
    }

    fn serve_stream(&self, request: ClientRequest) -> Response<ResponseBody> {
        let format = StreamFormat {
            preamble: None,
            collect_records: Self::collect_records,
            heartbeat: STREAM_HEARTBEAT,
        };

        self.create_stream_response(&request, format, BATCHES, "no-cache, no-transform")
    }

    fn create_stream_response(
        &self,
        request: &ClientRequest,
        format: StreamFormat,
        content_type: &'static str,
        cache_control: &'static str,
    ) -> Response<ResponseBody> {
        let client = match self.find_client(request) {
            Ok(client) => client,
            Err(status) => return Self::create_status_response(status),
        };
        let (sender, body) = mpsc::channel(1);

        task::spawn_local(Self::send_down(
            client,
            request.last_batch,
            self.options.heartbeat,
            format,
            sender,
        ));

        let mut response = Response::new(ResponseBody::Stream(body));
        let headers = response.headers_mut();

        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(cache_control),
        );

        response
    }

    async fn send_down(
        client: Rc<Client>,
        mut last_batch: u64,
        heartbeat: Duration,
        format: StreamFormat,
        sender: mpsc::Sender<Bytes>,
    ) {
        let _stream_guard = client.begin_stream();

        if let Some(preamble) = format.preamble
            && sender.send(Bytes::from_static(preamble)).await.is_err()
        {
            return;
        }

        let mut ticks = Client::create_heartbeat(heartbeat);

        loop {
            client.open_record_stream(last_batch, &mut ticks).await;

            let next_chunk = (format.collect_records)(&client.backlog(), last_batch);
            let chunk = match next_chunk {
                Some((chunk, last_sequence)) => {
                    last_batch = last_sequence;

                    chunk
                }
                None => Bytes::from_static(format.heartbeat),
            };

            if sender.send(chunk).await.is_err() {
                return;
            }
        }
    }

    fn collect_events(backlog: &Backlog, last_batch: u64) -> Option<(Bytes, u64)> {
        let mut events = String::new();
        let last_sequence = backlog.visit_records(last_batch, |sequence, batch| {
            let _ = write!(events, "id: {sequence}\ndata: ");

            STANDARD.encode_string(batch, &mut events);
            events.push_str("\n\n");
        })?;

        Some((Bytes::from(events), last_sequence))
    }

    fn collect_records(backlog: &Backlog, last_batch: u64) -> Option<(Bytes, u64)> {
        let (records, last_sequence) = backlog.collect_records(last_batch)?;

        Some((Bytes::copy_from_slice(records), last_sequence))
    }

    fn find_client(&self, request: &ClientRequest) -> Result<Rc<Client>, StatusCode> {
        let TransportClaim::Transport(id) = request.transport else {
            return Err(StatusCode::BAD_REQUEST);
        };
        let client = self.find(id).ok_or(StatusCode::NOT_FOUND)?;

        if request.has_acknowledgement {
            client.acknowledge(request.last_batch);
        }

        Ok(client)
    }

    fn create_batch_response(records: Bytes) -> Response<ResponseBody> {
        let mut response = Response::new(ResponseBody::create_full(records));

        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(BATCHES));

        response
    }

    fn create_status_response(status: StatusCode) -> Response<ResponseBody> {
        let mut response = Response::new(ResponseBody::create_empty());

        *response.status_mut() = status;

        response
    }
}
