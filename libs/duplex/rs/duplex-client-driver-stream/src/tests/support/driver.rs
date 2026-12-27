use std::future::Future;

use tokio::runtime::Builder;
use tokio::task::LocalSet;

pub struct RuntimeSupport;

impl RuntimeSupport {
    pub fn run_local<F: Future>(future: F) -> F::Output {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime builds");

        LocalSet::new().block_on(&runtime, future)
    }
}
