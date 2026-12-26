use std::time::Duration;

use super::Session;

pub const LIMIT: usize = 1024;

pub const SWEEP_PERIOD: Duration = Duration::from_secs(1);

pub const WAIT_DURATION: Duration = Duration::from_millis(50);

pub struct LongPollFixture;

impl LongPollFixture {
    pub fn poll_after(client: &Session, sequence: u64) -> u64 {
        Self::poll_within(client, sequence, Duration::from_millis(1))
    }

    pub fn poll_within(client: &Session, sequence: u64, timeout: Duration) -> u64 {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("Tokio's runtime builds");

        runtime.block_on(client.poll_records(sequence, timeout))
    }
}
