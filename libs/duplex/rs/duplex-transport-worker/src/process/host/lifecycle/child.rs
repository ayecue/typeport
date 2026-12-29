use std::future::Future;
use std::io;
use std::pin::Pin;
use std::process::ExitStatus;

/// `None` represents an in-process worker without an exit status.
pub type ExitFuture<'c> = Pin<Box<dyn Future<Output = io::Result<Option<ExitStatus>>> + 'c>>;

pub trait Child: 'static {
    fn id(&self) -> Option<u32>;

    fn wait(&mut self) -> ExitFuture<'_>;

    fn start_kill(&mut self) -> io::Result<()>;
}

impl Child for tokio::process::Child {
    fn id(&self) -> Option<u32> {
        tokio::process::Child::id(self)
    }

    fn wait(&mut self) -> ExitFuture<'_> {
        Box::pin(async move { tokio::process::Child::wait(self).await.map(Some) })
    }

    fn start_kill(&mut self) -> io::Result<()> {
        tokio::process::Child::start_kill(self)
    }
}
