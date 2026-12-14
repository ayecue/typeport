use std::io;
use std::sync::mpsc;
use std::thread::JoinHandle;

pub struct ThreadSetup(mpsc::SyncSender<io::Result<()>>);

impl ThreadSetup {
    pub fn spawn(
        name: &str,
        body: impl FnOnce(ThreadSetup) + Send + 'static,
    ) -> io::Result<JoinHandle<()>> {
        let (report, report_receiver) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || body(Self(report)))?;

        match report_receiver.recv() {
            Ok(Ok(())) => Ok(thread),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(io::Error::other(format!(
                "the thread {name} panicked while it set up its state"
            ))),
        }
    }

    pub fn succeed(self) {
        let _ = self.0.send(Ok(()));
    }

    pub fn fail(self, error: io::Error) {
        let _ = self.0.send(Err(error));
    }
}
