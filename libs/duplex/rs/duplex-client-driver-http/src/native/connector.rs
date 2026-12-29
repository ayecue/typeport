use bytes::Bytes;
use duplex_core::ErrorCode;
use http::{Request, Response};
use http_body_util::Full;
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

use super::Body;
use crate::{HttpOptions, OptionsError};

pub(crate) struct Connector(Client<HttpsConnector<HttpConnector>, Full<Bytes>>);

impl Connector {
    pub(crate) fn new(options: HttpOptions) -> Result<Self, OptionsError> {
        let mut roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

        for root in options.additional_roots {
            roots
                .add(root.into())
                .map_err(|_| OptionsError::InvalidTls)?;
        }

        #[allow(
            deprecated,
            reason = "use the workspace ring backend explicitly, independent of global rustls configuration"
        )]
        let provider = ring::default_provider();
        let tls = ClientConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()
            .map_err(|_| OptionsError::InvalidTls)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = HttpsConnectorBuilder::new()
            .with_tls_config(tls)
            .https_or_http()
            .enable_http1()
            .build();
        let client = Client::builder(TokioExecutor::new())
            .retry_canceled_requests(false)
            .build(connector);

        Ok(Self(client))
    }

    pub(crate) async fn send(
        &self,
        request: Request<Vec<u8>>,
    ) -> Result<Response<Body>, ErrorCode> {
        let response = self
            .0
            .request(request.map(|body| Full::new(Bytes::from(body))))
            .await
            .map_err(|_| ErrorCode::ConnectionLoss)?;

        Ok(response.map(Body))
    }
}
