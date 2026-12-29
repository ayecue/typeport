use std::path::Path;
use std::sync::Arc;
use std::{fs, io};

use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use tokio_rustls::rustls::{ClientConfig, RootCertStore, ServerConfig};
use tokio_rustls::{TlsAcceptor, TlsConnector};

fn encode_pem(label: &str, der: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut b64 = String::with_capacity(der.len().div_ceil(3) * 4);

    for chunk in der.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;

        b64.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        b64.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        b64.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        b64.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }

    let mut pem = format!("-----BEGIN {label}-----\n");

    for line in b64.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(line).expect("ascii base64"));
        pem.push('\n');
    }

    pem.push_str("-----END ");
    pem.push_str(label);
    pem.push_str("-----\n");

    pem
}

pub struct TestTls;

impl TestTls {
    pub fn write_self_signed(dir: &Path) -> io::Result<()> {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .map_err(io::Error::other)?;

        fs::create_dir_all(dir)?;
        fs::write(
            dir.join("cert.pem"),
            encode_pem("CERTIFICATE", cert.cert.der().as_ref()),
        )?;
        fs::write(
            dir.join("key.pem"),
            encode_pem("PRIVATE KEY", &cert.signing_key.serialize_der()),
        )?;

        Ok(())
    }

    #[expect(deprecated, reason = "workspace uses the rustls ring crypto provider")]
    pub fn server_acceptor(dir: &Path) -> io::Result<TlsAcceptor> {
        let cert = CertificateDer::from_pem_file(dir.join("cert.pem")).map_err(io::Error::other)?;
        let key = PrivateKeyDer::from_pem_file(dir.join("key.pem")).map_err(io::Error::other)?;
        let provider = Arc::new(ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .map_err(io::Error::other)?;

        Ok(TlsAcceptor::from(Arc::new(config)))
    }

    #[expect(deprecated, reason = "workspace uses the rustls ring crypto provider")]
    pub fn client_connector(dir: &Path) -> io::Result<TlsConnector> {
        let cert = CertificateDer::from_pem_file(dir.join("cert.pem")).map_err(io::Error::other)?;
        let mut roots = RootCertStore::empty();

        roots.add(cert).map_err(io::Error::other)?;

        let provider = Arc::new(ring::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_root_certificates(roots)
            .with_no_client_auth();

        Ok(TlsConnector::from(Arc::new(config)))
    }

    #[must_use]
    pub fn server_name() -> ServerName<'static> {
        ServerName::try_from("localhost").expect("valid server name")
    }
}
