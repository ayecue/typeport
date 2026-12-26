use duplex_core::ErrorCode;
use duplex_transport::WeakTransport;
use duplex_transport_http::{BATCHES, EVENT_STREAM, Events, Records, TransportId};
use http::{Response, StatusCode, header};

use super::{Connection, Flow};
use crate::platform::Body;
use crate::{DownstreamMode, HttpDriver, Mode};

impl Connection {
    pub(super) async fn read_downstream<M: DownstreamMode>(
        &self,
        flow: &Flow,
        receiver: &WeakTransport<HttpDriver<M>>,
        id: TransportId,
    ) -> Result<(), ErrorCode> {
        loop {
            flow.wait().await?;

            let cursor = flow.cursor.sequence();
            let response = self.request(Some(id), cursor, None).await?;

            if M::MODE != Mode::LongPoll
                && cursor != 0
                && matches!(
                    response.status(),
                    StatusCode::NOT_FOUND | StatusCode::SERVICE_UNAVAILABLE
                )
            {
                // The previous stream ended cleanly and the provider has retired the session.
                return Ok(());
            }

            Self::check_status(response.status())?;
            if response.status() != StatusCode::NO_CONTENT {
                self.read_response(flow, receiver, response).await?;
            }

            // A provider can end the GET to collect a cursor that a paused POST cannot carry.
            // Heartbeats and duplicates alone must not trigger an endless series of GETs.
            if M::MODE != Mode::LongPoll && flow.cursor.sequence() == cursor {
                return Ok(());
            }
        }
    }

    pub(super) async fn read_response<M: DownstreamMode>(
        &self,
        flow: &Flow,
        receiver: &WeakTransport<HttpDriver<M>>,
        response: Response<Body>,
    ) -> Result<(), ErrorCode> {
        let content_type = if M::MODE == Mode::EventStream {
            EVENT_STREAM
        } else {
            BATCHES
        };

        if !response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(content_type))
        {
            return Err(ErrorCode::MalformedMessage);
        }

        let mut body = response.into_body();
        let mut binary = Vec::new();
        let mut events = Events::default();

        loop {
            flow.wait().await?;

            let Some(chunk) = body.next().await? else {
                break;
            };

            for bytes in chunk.chunks(8192) {
                let mut input = bytes;

                if M::MODE == Mode::EventStream {
                    while let Some((id, batch)) = events
                        .read(&mut input, self.limit)
                        .map_err(|_| ErrorCode::MalformedMessage)?
                    {
                        Self::deliver(flow, receiver, id, &batch).await?;
                    }
                } else {
                    binary.extend_from_slice(input);

                    let mut tail = binary.as_slice();

                    while let Some(record) = Records::take(&mut tail, self.limit)
                        .map_err(|_| ErrorCode::MalformedMessage)?
                    {
                        if record.is_empty() && M::MODE == Mode::ByteStream {
                            continue;
                        }

                        let (id, batch) =
                            Records::decode(record).map_err(|_| ErrorCode::MalformedMessage)?;

                        Self::deliver(flow, receiver, id, batch).await?;
                    }

                    binary.drain(..binary.len() - tail.len());
                }
            }
        }

        if !binary.is_empty() || !events.is_complete() {
            return Err(ErrorCode::MalformedMessage);
        }

        Ok(())
    }

    async fn deliver<M: DownstreamMode>(
        flow: &Flow,
        receiver: &WeakTransport<HttpDriver<M>>,
        id: u64,
        batch: &[u8],
    ) -> Result<(), ErrorCode> {
        flow.wait().await?;
        if flow.cursor.advance(id) {
            receiver.receive(batch);
            if M::MODE != Mode::LongPoll {
                flow.notify_writer();
            }
        } else if id > flow.cursor.sequence() && M::MODE != Mode::LongPoll {
            // Only a poll can race a second response containing the missing sequence.
            return Err(ErrorCode::MalformedMessage);
        }

        Ok(())
    }
}
