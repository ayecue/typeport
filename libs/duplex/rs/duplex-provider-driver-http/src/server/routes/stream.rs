use std::time::Duration;

use bytes::Bytes;
use duplex_transport_http::{
    BATCHES, DownstreamMode, EVENT_STREAM, Events, Records, RequestHeaders,
};
use hyper::Response;
use hyper::header::{self, HeaderValue};
use tokio::sync::mpsc;
use tokio::task;

use crate::ResponseBody;
use crate::server::Server;
use crate::session::{Backlog, Session};

struct StreamFormat {
    preamble: Option<&'static [u8]>,
    collect_records: fn(&Backlog, u64) -> Option<(Bytes, u64)>,
    heartbeat: &'static [u8],
}

impl<M: DownstreamMode> Server<M> {
    pub(super) fn serve_events(&self, request: RequestHeaders) -> Response<ResponseBody> {
        let format = StreamFormat {
            preamble: Some(Events::PREAMBLE),
            collect_records: Self::collect_events,
            heartbeat: Events::HEARTBEAT,
        };

        self.create_stream_response(&request, format, EVENT_STREAM, "no-cache")
    }

    pub(super) fn serve_stream(&self, request: RequestHeaders) -> Response<ResponseBody> {
        let format = StreamFormat {
            preamble: None,
            collect_records: Self::collect_records,
            heartbeat: Records::HEARTBEAT,
        };

        self.create_stream_response(&request, format, BATCHES, "no-cache, no-transform")
    }

    fn create_stream_response(
        &self,
        request: &RequestHeaders,
        format: StreamFormat,
        content_type: &'static str,
        cache_control: &'static str,
    ) -> Response<ResponseBody> {
        let client = match self.find_client(request) {
            Ok(client) => client,
            Err(status) => return Self::create_status_response(status),
        };
        let (sender, body) = mpsc::channel(1);

        let heartbeat = self.options.heartbeat;
        let last = request.last_batch;

        task::spawn_local(async move {
            tokio::select! {
                () = client.wait_for_disconnect() => {}
                () = Self::send_down(&client, last, heartbeat, format, sender) => {}
            }
        });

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
        client: &Session,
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

        let mut ticks = Session::create_heartbeat(heartbeat);

        loop {
            tokio::select! {
                () = sender.closed() => return,
                () = client.open_record_stream(last_batch, &mut ticks) => {}
            }

            if !client.is_connected() {
                return;
            }

            let next_chunk = (format.collect_records)(&client.backlog(), last_batch);

            if let Some((chunk, last_sequence)) = next_chunk {
                if sender.send(chunk).await.is_err() {
                    return;
                }

                last_batch = last_sequence;
                client.record_handoff(last_batch);
            } else if client.should_release_stream(last_batch)
                || client.backlog().is_overloaded()
                || sender
                    .send(Bytes::from_static(format.heartbeat))
                    .await
                    .is_err()
            {
                return;
            }
        }
    }

    fn collect_events(backlog: &Backlog, last_batch: u64) -> Option<(Bytes, u64)> {
        let mut events = String::new();
        let last_sequence = backlog.visit_records(last_batch, |sequence, batch| {
            Events::append(&mut events, sequence, batch);
        })?;

        Some((Bytes::from(events), last_sequence))
    }
}
