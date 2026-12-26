use duplex_core::ErrorCode;
use duplex_transport::WeakTransport;
use duplex_transport_http::{RequestHeaders, TransportClaim, TransportId};
use http::StatusCode;

use super::{Connection, Flow};
use crate::{DownstreamMode, HttpDriver, Mode};

impl Connection {
    pub(super) async fn send_posts<M: DownstreamMode>(
        &self,
        flow: &Flow,
        receiver: &WeakTransport<HttpDriver<M>>,
        id: TransportId,
    ) -> Result<(), ErrorCode> {
        let mut acknowledged = (M::MODE != Mode::LongPoll).then_some(0);

        loop {
            let body = flow.next_post(acknowledged).await?;

            acknowledged = acknowledged.map(|_| flow.cursor.sequence());
            self.post(flow, receiver, Some(id), body).await?;
        }
    }

    pub(super) async fn post<M: DownstreamMode>(
        &self,
        flow: &Flow,
        receiver: &WeakTransport<HttpDriver<M>>,
        id: Option<TransportId>,
        body: Vec<u8>,
    ) -> Result<TransportId, ErrorCode> {
        let has_batch = !body.is_empty();
        let response = self.request(id, flow.cursor.sequence(), Some(body)).await?;

        Self::check_status(response.status())?;

        let id = match (id, RequestHeaders::parse(response.headers()).transport) {
            (Some(current), TransportClaim::Nothing) => current,
            (current, TransportClaim::Transport(next)) if current.is_none_or(|id| id == next) => {
                next
            }
            _ => return Err(ErrorCode::ConnectionLoss),
        };

        if response.status() != StatusCode::NO_CONTENT {
            if M::MODE == Mode::LongPoll {
                self.read_response(flow, receiver, response).await?;
            } else if response.into_body().next().await?.is_some() {
                return Err(ErrorCode::MalformedMessage);
            }
        }

        if has_batch {
            flow.release();
            receiver.resume_writes();
        }

        Ok(id)
    }
}
