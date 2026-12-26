use tokio::task::LocalSet;

pub struct LocalRuntime;

impl LocalRuntime {
    pub fn run<F: Future>(future: F) -> F::Output {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .expect("Tokio's runtime builds");

        LocalSet::new().block_on(&runtime, future)
    }
}
