pub struct RuntimeRunner;

impl RuntimeRunner {
    pub fn run_local<F: std::future::Future>(future: F) -> F::Output {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime builds");

        tokio::task::LocalSet::new().block_on(&runtime, future)
    }
}
