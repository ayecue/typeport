use std::sync::{Arc, Mutex};

use duplex_tokio::LocalCaller;

use crate::handler::WorkerChannelOf;
use crate::work_provider::CountReport;

pub struct ThreadState {
    pub call_count: u32,
    pub relay: LocalCaller<WorkerChannelOf>,
    pub last_count: Arc<Mutex<CountReport>>,
}
