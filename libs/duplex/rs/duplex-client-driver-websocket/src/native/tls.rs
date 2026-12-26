use std::net::IpAddr;
use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

use crate::ConnectError;

pub struct TlsConfig;

impl TlsConfig {
    /// Trusts the Mozilla root certificates.
    pub fn create_default_client_config() -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();

        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

        Self::create_client_config(roots)
    }

    #[expect(deprecated, reason = "workspace uses the rustls ring crypto provider")]
    pub fn create_client_config(roots: RootCertStore) -> Arc<ClientConfig> {
        let provider = Arc::new(ring::default_provider());

        Arc::new(
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("ring provider supports safe default TLS protocol versions")
                .with_root_certificates(roots)
                .with_no_client_auth(),
        )
    }

    pub fn parse_server_name(host: &str) -> Result<ServerName<'static>, ConnectError> {
        let bare = host
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .unwrap_or(host);

        if let Ok(ip) = bare.parse::<IpAddr>() {
            return Ok(ServerName::IpAddress(ip.into()));
        }

        ServerName::try_from(bare.to_owned())
            .map_err(|_| ConnectError::InvalidServerName(host.to_owned()))
    }

    pub async fn connect<S>(
        stream: S,
        host: &str,
        config: Option<&Arc<ClientConfig>>,
    ) -> Result<TlsStream<S>, ConnectError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let server_name = Self::parse_server_name(host)?;
        let config = config
            .cloned()
            .unwrap_or_else(Self::create_default_client_config);

        TlsConnector::from(config)
            .connect(server_name, stream)
            .await
            .map_err(ConnectError::Tls)
    }
}
