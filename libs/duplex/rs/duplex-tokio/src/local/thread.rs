use std::io;
use std::rc::Rc;
use std::thread::JoinHandle;

use tokio::runtime::Builder;
use tokio::sync::oneshot;
use tokio::task::LocalSet;

use super::caller::LocalCaller;
use crate::ThreadSetup;

pub struct LocalThread<S: 'static> {
    caller: LocalCaller<S>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl<S: 'static> LocalThread<S> {
    pub fn start(
        name: &str,
        setup: impl FnOnce() -> io::Result<S> + Send + 'static,
    ) -> io::Result<Self> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let (caller, jobs) = LocalCaller::create();
        let (stop, stop_signal) = oneshot::channel::<()>();
        let thread = ThreadSetup::spawn(name, move |thread_setup| {
            let local = LocalSet::new();

            local.block_on(&runtime, async move {
                let state = match setup() {
                    Ok(state) => Rc::new(state),
                    Err(error) => return thread_setup.fail(error),
                };

                thread_setup.succeed();

                tokio::select! {
                    biased;
                    () = LocalCaller::run(state, jobs) => {}
                    _ = stop_signal => {}
                }
            });

            let _runtime_context = runtime.enter();

            drop(local);
        })?;

        Ok(Self {
            caller,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn caller(&self) -> LocalCaller<S> {
        self.caller.clone()
    }
}

impl<S: 'static> Drop for LocalThread<S> {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }

        if let Some(thread) = self.thread.take()
            && thread.thread().id() != std::thread::current().id()
        {
            let _ = thread.join();
        }
    }
}
