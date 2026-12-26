use std::pin::pin;

use duplex_core::ErrorCode;
use duplex_transport::WeakTransport;
use duplex_transport_http::TransportId;
use futures_util::future::{Either, select};
use http::{Request, Response, StatusCode, Uri, header};

use super::Flow;
use crate::platform::{Body, Connector};
use crate::{
    DownstreamMode, HttpDriver, HttpOptions, Mode, OptionsError, RECEIVED_HEADER, TRANSPORT_HEADER,
};

pub(crate) struct Connection {
    connector: Connector,
    base: Uri,
    downstream: Uri,
    pub(super) limit: usize,
}

impl Connection {
    pub(crate) fn new(options: HttpOptions, mode: Mode) -> Result<Self, OptionsError> {
        let (base, downstream) = options.urls(mode)?;

        Ok(Self {
            limit: options.max_record_bytes,
            connector: Connector::new(options)?,
            base,
            downstream,
        })
    }

    pub(crate) async fn run<M: DownstreamMode>(
        &self,
        flow: &Flow,
        receiver: &WeakTransport<HttpDriver<M>>,
    ) -> Result<(), ErrorCode> {
        let initial = flow.next_post(None).await?;
        let id = self.post(flow, receiver, None, initial).await?;
        let writer = pin!(self.send_posts(flow, receiver, id));
        let reader = pin!(self.read_downstream(flow, receiver, id));

        match select(writer, reader).await {
            Either::Left((result, _)) | Either::Right((result, _)) => result,
        }
    }

    pub(super) async fn request(
        &self,
        id: Option<TransportId>,
        cursor: u64,
        post: Option<Vec<u8>>,
    ) -> Result<Response<Body>, ErrorCode> {
        let mut builder = if post.is_some() {
            Request::post(&self.base).header(header::CONTENT_TYPE, duplex_transport_http::BATCHES)
        } else {
            Request::get(&self.downstream)
        };

        if let Some(id) = id {
            builder = builder.header(TRANSPORT_HEADER, id.to_header());
        }

        let request = builder
            .header(RECEIVED_HEADER, cursor)
            .body(post.unwrap_or_default())
            .map_err(|_| ErrorCode::ConnectionLoss)?;

        self.connector.send(request).await
    }

    pub(super) fn check_status(status: StatusCode) -> Result<(), ErrorCode> {
        match status {
            StatusCode::OK | StatusCode::NO_CONTENT => Ok(()),
            StatusCode::PAYLOAD_TOO_LARGE => Err(ErrorCode::Overload),
            _ => Err(ErrorCode::ConnectionLoss),
        }
    }
}
