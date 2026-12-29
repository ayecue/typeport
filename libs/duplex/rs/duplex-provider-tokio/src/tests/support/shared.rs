use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use duplex_tokio::WorkerPool;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::Server;

pub struct Probe {
    drop_tx: Sender<()>,
}

impl Probe {
    pub fn create(start_signal: &Sender<()>, drop_tx: Sender<()>) -> Self {
        start_signal.send(()).expect("started receiver is alive");

        Self { drop_tx }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        let _ = self.drop_tx.send(());
    }
}

pub struct ServerHarness;

impl ServerHarness {
    pub fn start<F, Fut>(
        pool: Arc<WorkerPool>,
        listener: StdTcpListener,
        serve: F,
    ) -> (SocketAddr, oneshot::Sender<()>, std::thread::JoinHandle<()>)
    where
        F: Fn(tokio::net::TcpStream) -> Fut + Clone + Send + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        listener
            .set_nonblocking(true)
            .expect("std listener nonblocking");

        let address = listener.local_addr().expect("listener local address");
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        let handle = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("server runtime builds");

            runtime.block_on(async move {
                let listener = TcpListener::from_std(listener).expect("tokio listener from std");
                let serve_future = Server::serve_tcp(&pool, listener, serve);

                tokio::pin!(serve_future);

                tokio::select! {
                    () = &mut serve_future => {}
                    _ = &mut stop_rx => {}
                }
            });
        });

        (address, stop_tx, handle)
    }

    pub fn bind_std() -> StdTcpListener {
        StdTcpListener::bind("127.0.0.1:0").expect("std listener binds")
    }

    pub async fn read_exact(
        stream: &tokio::net::TcpStream,
        mut buf: &mut [u8],
    ) -> std::io::Result<()> {
        while !buf.is_empty() {
            stream.readable().await?;

            match stream.try_read(buf) {
                Ok(0) => {
                    return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
                }
                Ok(read) => {
                    buf = &mut buf[read..];
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
        }

        Ok(())
    }

    pub async fn write_all(stream: &tokio::net::TcpStream, mut buf: &[u8]) -> std::io::Result<()> {
        while !buf.is_empty() {
            stream.writable().await?;

            match stream.try_write(buf) {
                Ok(0) => {
                    return Err(std::io::Error::from(std::io::ErrorKind::WriteZero));
                }
                Ok(byte_count) => {
                    buf = &buf[byte_count..];
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
        }

        Ok(())
    }
}
