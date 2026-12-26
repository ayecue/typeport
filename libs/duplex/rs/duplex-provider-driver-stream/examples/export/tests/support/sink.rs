use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use crate::worker::ExportWorker;

pub(super) struct BlockedSink {
    started: Receiver<u64>,
    resume: SyncSender<bool>,
}

impl BlockedSink {
    pub fn start(owners: usize, slots: usize) -> (ExportWorker, Self) {
        let (entered, started) = sync_channel(1);
        let (resume, blocked) = sync_channel(1);
        let worker = ExportWorker::start(
            owners,
            slots,
            1,
            || {},
            move |batch| {
                entered.send(batch.sampler_id).unwrap();
                assert_ne!(blocked.recv(), Ok(true), "sink panic");

                Ok(())
            },
        )
        .unwrap();

        (worker, Self { started, resume })
    }

    pub fn expect_sampler(&self, id: u64) {
        assert_eq!(self.started.recv_timeout(Duration::from_secs(2)), Ok(id));
    }

    pub fn release(&self) {
        self.resume.send(false).unwrap();
    }

    pub fn trigger_panic(&self) {
        self.resume.send(true).unwrap();
    }

    pub fn expect_stop(&self) {
        assert_eq!(
            self.started.recv_timeout(Duration::from_secs(2)),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
