use std::future::Future;

use tokio::io::AsyncReadExt;
use tokio::task::{self, LocalSet};

pub struct LocalRuntime;

impl LocalRuntime {
    pub fn run<F: Future>(future: F) -> F::Output {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("Tokio's runtime builds");

        LocalSet::new().block_on(&runtime, future)
    }

    pub fn run_until_eof<F>(future: F)
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        Self::run(async move {
            let handle = task::spawn_local(future);
            let mut input = Vec::new();
            let _ = tokio::io::stdin().read_to_end(&mut input).await;

            handle.abort();
        });
    }
}

#[cfg(all(test, feature = "tokio"))]
#[path = "tests/local.rs"]
mod tests;
