use std::net::SocketAddr;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct Peer(pub SocketAddr);

impl Peer {
    pub async fn request(&self, method: &str, path: &str, headers: &str, body: &[u8]) -> String {
        let mut stream = TcpStream::connect(self.0).await.unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/octet-stream\r\n{headers}Content-Length: {}\r\n\r\n",
            body.len()
        );

        stream.write_all(request.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();

        let mut response = Vec::new();

        stream.read_to_end(&mut response).await.unwrap();

        let end = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();

        String::from_utf8_lossy(&response[..end]).to_ascii_lowercase()
    }

    pub async fn post(&self, body: &[u8]) -> String {
        self.request("POST", "/duplex", "duplex-received: 0\r\n", body)
            .await
    }
}
