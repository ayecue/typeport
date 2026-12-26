use std::net::SocketAddr;
use std::sync::Arc;

use duplex_client_driver_websocket::TlsConfig;
use duplex_provider_driver_websocket::{ProviderOptions, UpgradeHandshake};
use duplex_transport_websocket::WebSocketConnection;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer,
    KeyPair, KeyUsagePurpose,
};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::{ClientConfig, RootCertStore, ServerConfig};

pub struct TestCertificateAuthority {
    ca_cert: Certificate,
    issuer: Issuer<'static, KeyPair>,
}

pub struct ServerIdentity {
    cert_chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
}

impl TestCertificateAuthority {
    pub fn generate() -> Self {
        let mut params = CertificateParams::new(Vec::new()).expect("valid CA params");

        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![
            KeyUsagePurpose::DigitalSignature,
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::CrlSign,
        ];

        let key_pair = KeyPair::generate().expect("CA key pair");
        let ca_cert = params.self_signed(&key_pair).expect("CA self-sign");

        Self {
            ca_cert,
            issuer: Issuer::new(params, key_pair),
        }
    }

    pub fn issue_server(&self, subject_alt_names: Vec<String>) -> ServerIdentity {
        let mut params = CertificateParams::new(subject_alt_names).expect("valid leaf params");

        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

        let key_pair = KeyPair::generate().expect("leaf key pair");
        let leaf = params
            .signed_by(&key_pair, &self.issuer)
            .expect("leaf signed by CA");

        ServerIdentity {
            cert_chain: vec![leaf.der().clone(), self.ca_cert.der().clone()],
            key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pair.serialize_der())),
        }
    }

    pub fn client_config(&self) -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();

        roots
            .add(self.ca_cert.der().clone())
            .expect("add test CA to root store");

        TlsConfig::create_client_config(roots)
    }
}

impl ServerIdentity {
    #[expect(deprecated, reason = "workspace uses the rustls ring crypto provider")]
    pub fn create_acceptor(self) -> TlsAcceptor {
        let provider = Arc::new(ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("safe default TLS versions")
            .with_no_client_auth()
            .with_single_cert(self.cert_chain, self.key)
            .expect("valid TLS server certificate");

        TlsAcceptor::from(Arc::new(config))
    }
}

pub struct TestTlsWebSocketServer {
    address: SocketAddr,
    task: JoinHandle<Option<WebSocketConnection>>,
}

impl TestTlsWebSocketServer {
    pub async fn accept_one(identity: ServerIdentity, options: ProviderOptions) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind TLS TCP");
        let address = listener.local_addr().expect("TLS local addr");
        let acceptor = identity.create_acceptor();

        let task = tokio::task::spawn_local(async move {
            let (tcp, _) = listener.accept().await.ok()?;
            let tls = acceptor.accept(tcp).await.ok()?;

            UpgradeHandshake::accept(tls, &options).await.ok()
        });

        Self { address, task }
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.address
    }

    pub async fn finish(self) -> Option<WebSocketConnection> {
        self.task.await.ok().flatten()
    }
}
