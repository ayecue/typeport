use bytes::Bytes;
use duplex_core::ErrorCode;
use http_body_util::BodyExt;
use hyper::body::Incoming;

pub(crate) struct Body(pub(super) Incoming);

impl Body {
    pub(crate) async fn next(&mut self) -> Result<Option<Bytes>, ErrorCode> {
        while let Some(frame) = self.0.frame().await {
            if let Ok(data) = frame.map_err(|_| ErrorCode::ConnectionLoss)?.into_data() {
                return Ok(Some(data));
            }
        }

        Ok(None)
    }
}
