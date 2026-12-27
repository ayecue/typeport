use std::cell::Cell;
use std::future::Future;

use futures_channel::{mpsc, oneshot};

use super::listener::BootstrapSubscription;
use super::scope::PanicRegistry;
use super::{BootstrapError, BootstrapPortTable, WorkerListener, WorkerScope};

/// Receives the ports that a host transfers to this worker.
pub struct WorkerBootstrap;

impl WorkerBootstrap {
    /// Call during module initialization to install the listener before the first host message arrives.
    ///
    /// `configure` claims every transferred port and registers its channels. The ports start
    /// after it returns. The future ignores later bootstraps; use [`Self::listen`] to accept them.
    pub fn accept<H: 'static, E: 'static>(
        configure: impl FnOnce(&mut BootstrapPortTable) -> Result<H, E> + 'static,
    ) -> impl Future<Output = Result<WorkerScope<H>, BootstrapError<E>>> {
        let (sender, receiver) = oneshot::channel();
        let setup = Cell::new(Some((configure, sender)));
        let subscription = BootstrapSubscription::install(move |message| {
            let Some((configure, sender)) = setup.take() else {
                return;
            };

            if let Some(ports) = message.claim() {
                let _ = sender.send(WorkerScope::open(ports, configure));
            }
        });

        async move {
            let result = receiver.await;

            drop(subscription);

            match result {
                Ok(result) => result,
                // The subscription owns the sender until a bootstrap arrives.
                Err(_) => std::future::pending().await,
            }
        }
    }

    /// Accepts any number of hosts. Each bootstrap yields its own scope.
    pub fn listen<H: 'static, E: 'static>(
        configure: impl Fn(&mut BootstrapPortTable) -> Result<H, E> + 'static,
    ) -> WorkerListener<H, E> {
        let (sender, receiver) = mpsc::unbounded();
        let subscription = BootstrapSubscription::install(move |message| {
            if let Some(ports) = message.claim() {
                let _ = sender.unbounded_send(WorkerScope::open(ports, &configure));
            }
        });

        WorkerListener::new(subscription, receiver)
    }

    /// Closes the channels of every scope with `Panic` when this worker panics.
    pub fn report_panics() {
        PanicRegistry::install_hook();
    }
}
