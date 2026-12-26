use std::sync::mpsc;

/// Blocks a handler thread until its test releases it. A failing test drops the sender, which releases it too.
pub struct Gate(mpsc::Receiver<()>);

impl Gate {
    pub fn create() -> (mpsc::Sender<()>, Self) {
        let (release, receiver) = mpsc::channel();

        (release, Self(receiver))
    }

    pub fn wait(&self) {
        let _ = self.0.recv();
    }
}
