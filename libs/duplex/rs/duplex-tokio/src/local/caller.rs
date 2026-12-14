use std::future::Future;
use std::rc::Rc;

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task;

use super::error::{CallError, ThreadEnd};
use super::stream::CallStream;
use super::writer::CallWriter;

pub(super) type Job<S> = Box<dyn FnOnce(&Rc<S>) + Send>;

pub struct LocalCaller<S: 'static> {
    jobs: UnboundedSender<Job<S>>,
}

impl<S: 'static> LocalCaller<S> {
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn serve(state: S) -> Self {
        let (caller, jobs) = Self::create();

        task::spawn_local(Self::run(Rc::new(state), jobs));

        caller
    }

    pub(super) fn create() -> (Self, UnboundedReceiver<Job<S>>) {
        let (jobs, job_receiver) = mpsc::unbounded_channel();

        (Self { jobs }, job_receiver)
    }

    pub(super) async fn run(state: Rc<S>, mut jobs: UnboundedReceiver<Job<S>>) {
        while let Some(job) = jobs.recv().await {
            job(&state);
        }
    }

    /// Dropping the returned future drops the job's future, which isn't polled again.
    pub async fn call<T, F, Fut>(&self, job: F) -> Result<T, ThreadEnd>
    where
        F: FnOnce(Rc<S>) -> Fut + Send + 'static,
        Fut: Future<Output = T> + 'static,
        T: Send + 'static,
    {
        self.submit(job)?.await.map_err(|_| ThreadEnd)
    }

    pub fn call_sync<T, F, Fut>(&self, job: F) -> Result<T, CallError>
    where
        F: FnOnce(Rc<S>) -> Fut + Send + 'static,
        Fut: Future<Output = T> + 'static,
        T: Send + 'static,
    {
        CallError::check_thread()?;

        self.submit(job)?
            .blocking_recv()
            .map_err(|_| CallError::ThreadEnd)
    }

    /// Dropping the returned stream drops the job's future, which isn't polled again: the job sees the cancellation
    /// through its `CallWriter` only until its next `await`.
    pub fn call_stream<I, T, F, Fut>(&self, capacity: usize, job: F) -> CallStream<I, T>
    where
        F: FnOnce(Rc<S>, CallWriter<I>) -> Fut + Send + 'static,
        Fut: Future<Output = T> + 'static,
        I: Send + 'static,
        T: Send + 'static,
    {
        let (item_queue, item_receiver) = mpsc::channel(capacity.max(1));
        let (reply, outcome) = oneshot::channel();
        let writer = CallWriter::new(item_queue);
        let _ = self.jobs.send(Box::new(move |state| {
            let cancellation_writer = writer.clone();
            let future = job(Rc::clone(state), writer);

            task::spawn_local(async move {
                tokio::select! {
                    biased;
                    () = cancellation_writer.await_cancel() => {}
                    output = future => {
                        let _ = reply.send(output);
                    }
                }
            });
        }));

        CallStream::new(item_receiver, outcome)
    }

    fn submit<T, F, Fut>(&self, job: F) -> Result<oneshot::Receiver<T>, ThreadEnd>
    where
        F: FnOnce(Rc<S>) -> Fut + Send + 'static,
        Fut: Future<Output = T> + 'static,
        T: Send + 'static,
    {
        let (mut reply, outcome) = oneshot::channel();

        self.jobs
            .send(Box::new(move |state| {
                let future = job(Rc::clone(state));

                task::spawn_local(async move {
                    let output = tokio::select! {
                        biased;
                        () = reply.closed() => None,
                        output = future => Some(output),
                    };

                    if let Some(output) = output {
                        let _ = reply.send(output);
                    }
                });
            }))
            .map_err(|_| ThreadEnd)?;

        Ok(outcome)
    }
}

impl<S: 'static> Clone for LocalCaller<S> {
    fn clone(&self) -> Self {
        Self {
            jobs: self.jobs.clone(),
        }
    }
}
