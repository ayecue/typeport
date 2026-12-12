use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;

use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Builder;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::task::{self, LocalSet};

use crate::Acceptor;

type Job = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()>>> + Send>;

struct Worker {
    job_sender: Option<UnboundedSender<Job>>,
    thread: Option<JoinHandle<()>>,
}

pub struct WorkerPool {
    workers: Vec<Worker>,
    next_worker: AtomicUsize,
}

impl WorkerPool {
    pub fn start(thread_count: usize) -> io::Result<Self> {
        let workers = (0..thread_count.max(1))
            .map(Self::spawn_worker)
            .collect::<io::Result<Vec<_>>>()?;

        Ok(Self {
            workers,
            next_worker: AtomicUsize::new(0),
        })
    }

    fn spawn_worker(index: usize) -> io::Result<Worker> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let (job_sender, mut job_receiver) = mpsc::unbounded_channel::<Job>();
        let thread = std::thread::Builder::new()
            .name(format!("duplex-hub-{index}"))
            .spawn(move || {
                LocalSet::new().block_on(&runtime, async move {
                    while let Some(job) = job_receiver.recv().await {
                        task::spawn_local(job());
                    }
                });
            })?;

        Ok(Worker {
            job_sender: Some(job_sender),
            thread: Some(thread),
        })
    }

    #[must_use]
    pub fn thread_count(&self) -> usize {
        self.workers.len()
    }

    pub fn spawn<F, Fut>(&self, job: F) -> usize
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let worker_index = self.next_worker.fetch_add(1, Ordering::Relaxed) % self.workers.len();

        self.spawn_on(worker_index, job);

        worker_index
    }

    pub fn spawn_on<F, Fut>(&self, worker_index: usize, job: F)
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let job: Job = Box::new(move || Box::pin(job()));

        if let Some(job_sender) = &self.workers[worker_index].job_sender {
            let _ = job_sender.send(job);
        }
    }

    pub async fn serve_tcp<F, Fut>(&self, listener: TcpListener, serve: F)
    where
        F: Fn(TcpStream) -> Fut + Clone + Send + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let acceptor = Acceptor::new(listener);

        loop {
            let (stream, _) = acceptor.accept().await;
            let Ok(stream) = stream.into_std() else {
                continue;
            };
            let serve = serve.clone();

            self.spawn(move || async move {
                if let Ok(stream) = TcpStream::from_std(stream) {
                    serve(stream).await;
                }
            });
        }
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        for worker in &mut self.workers {
            worker.job_sender.take();
        }

        let current_thread = std::thread::current().id();

        for worker in &mut self.workers {
            if let Some(thread) = worker.thread.take()
                && thread.thread().id() != current_thread
            {
                let _ = thread.join();
            }
        }
    }
}
