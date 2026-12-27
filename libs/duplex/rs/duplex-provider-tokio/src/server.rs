use duplex_tokio::WorkerPool;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use crate::Acceptor;

pub struct Server;

impl Server {
    /// Dropping this future closes the listener and cancels its connection futures on their owners.
    pub async fn serve_tcp<F, Fut>(pool: &WorkerPool, listener: TcpListener, serve: F)
    where
        F: Fn(TcpStream) -> Fut + Clone + Send + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let acceptor = Acceptor::new(listener);
        let (_lifetime, shutdown) = watch::channel(());

        loop {
            let (stream, _) = acceptor.accept().await;
            let Ok(stream) = stream.into_std() else {
                continue;
            };
            let serve = serve.clone();
            let mut shutdown = shutdown.clone();

            pool.spawn(move || async move {
                if let Ok(stream) = TcpStream::from_std(stream) {
                    tokio::select! {
                        biased;
                        _ = shutdown.changed() => {}
                        () = async move { serve(stream).await } => {}
                    }
                }
            });
        }
    }
}

#[cfg(test)]
#[path = "tests/server.rs"]
mod tests;
