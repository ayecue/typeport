use duplex_transport_websocket::WebSocketConnection;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{StatusCode, header};

use crate::ProviderOptions;

#[derive(Debug, Error)]
pub enum UpgradeError {
    #[error("upgrade rejected with HTTP status {0}")]
    Rejection(StatusCode),
    #[error("WebSocket upgrade handshake failed: {0}")]
    Handshake(#[source] Box<WsError>),
}

pub struct UpgradeHandshake;

impl UpgradeHandshake {
    pub fn validate_request(
        options: &ProviderOptions,
        request: &Request,
    ) -> Result<(), StatusCode> {
        if request.uri().path() != options.path {
            return Err(StatusCode::NOT_FOUND);
        }

        let origin = Self::header_value(request, header::ORIGIN);
        let host = Self::header_value(request, header::HOST);

        if !options.origin.allows(origin, host) {
            return Err(StatusCode::FORBIDDEN);
        }

        Ok(())
    }

    #[expect(
        clippy::result_large_err,
        reason = "tungstenite returns its error response by value"
    )]
    pub async fn accept<S>(
        stream: S,
        options: &ProviderOptions,
    ) -> Result<WebSocketConnection, UpgradeError>
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        let mut rejected_status = None;
        let check = |request: &Request, response: Response| match Self::validate_request(
            options, request,
        ) {
            Ok(()) => Ok(response),
            Err(status) => {
                rejected_status = Some(status);

                Err(Self::create_refusal(status))
            }
        };
        let config = options.limits.create_websocket_config();
        let socket =
            tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config)).await;

        match socket {
            Ok(socket) => Ok(WebSocketConnection::from_stream(socket, options.limits)),
            Err(error) => Err(rejected_status.map_or_else(
                || UpgradeError::Handshake(Box::new(error)),
                UpgradeError::Rejection,
            )),
        }
    }

    /// Reads the request before responding, so that the client receives the status.
    #[expect(
        clippy::result_large_err,
        reason = "tungstenite returns its error response by value"
    )]
    pub async fn refuse<S>(stream: S, status: StatusCode)
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        let refuse = |_request: &Request, _response: Response| Err(Self::create_refusal(status));
        let _ = tokio_tungstenite::accept_hdr_async(stream, refuse).await;
    }

    fn header_value(request: &Request, name: header::HeaderName) -> Option<&str> {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
    }

    fn create_refusal(status: StatusCode) -> ErrorResponse {
        let mut response = ErrorResponse::new(None);

        *response.status_mut() = status;

        response
    }
}
