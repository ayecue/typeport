use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use duplex_channel::{ChannelOptions, HandlerThread};
use duplex_scheduler::TokioScheduler;
use duplex_transport::Transport;
use tokio::sync::mpsc;

use super::gate::Gate;
use super::jobs_client::Caller;
use super::jobs_provider::{Run, Worker};
use crate::support::local::Local;

type LocalDriver = duplex_transport_worker::MemoryDriver<
    TokioScheduler,
    duplex_client_driver_worker::ClientWorker,
>;

type ProviderDriver = duplex_transport_worker::MemoryDriver<
    TokioScheduler,
    duplex_provider_driver_worker::ProviderWorker,
>;

pub struct JobPair {
    pub caller: duplex_client::ClientChannel<Caller, LocalDriver>,
    pub worker: duplex_provider::ProviderChannel<Worker, ProviderDriver>,
    _transports: (Transport<LocalDriver>, Transport<ProviderDriver>),
}

pub type SharedThread = Rc<RefCell<Option<HandlerThread<Vec<u32>>>>>;

/// The numbers of `Run` messages: `arrivals` when the channel receives them, `runs` when the handler thread runs them.
pub struct RunRecord {
    pub arrivals: mpsc::UnboundedReceiver<u32>,
    pub runs: Arc<Mutex<Vec<u32>>>,
}

impl JobPair {
    pub const DEADLINE: Duration = Duration::from_secs(5);
    pub const WINDOW: u32 = 4;

    pub fn connect() -> Self {
        let options = ChannelOptions {
            stream_window: Some(Self::WINDOW),
            ..ChannelOptions::default()
        };
        let (near, far) = Local::create_pair(TokioScheduler::new());
        let caller = duplex_client::Client::new(&near, options.clone())
            .connect()
            .expect("the caller attaches");
        let worker = duplex_provider::Provider::new(&far, options)
            .listen()
            .expect("the worker attaches");

        Self {
            caller,
            worker,
            _transports: (near, far),
        }
    }

    pub fn start_thread() -> SharedThread {
        Rc::new(RefCell::new(Some(
            HandlerThread::start("jobs", Vec::new).expect("the handler thread starts"),
        )))
    }

    /// The first call waits for `gate`. Each response is the number of calls that ran.
    pub fn handle_runs(&self, thread: &SharedThread, gate: Gate) -> RunRecord {
        let (arrival_sender, arrivals) = mpsc::unbounded_channel();
        let runs = Arc::new(Mutex::new(Vec::new()));
        let gate = RefCell::new(Some(gate));

        self.worker.handle({
            let (thread, runs) = (Rc::clone(thread), Arc::clone(&runs));

            move |run: Run, responder, _next| {
                let (gate, runs) = (gate.take(), Arc::clone(&runs));

                if let Some(thread) = &*thread.borrow() {
                    thread.respond(responder, move |numbers| {
                        runs.lock().expect("the runs are readable").push(run.number);
                        if let Some(gate) = gate {
                            gate.wait();
                        }

                        numbers.push(run.number);

                        Ok(u32::try_from(numbers.len()).expect("a small count"))
                    });
                }

                let _ = arrival_sender.send(run.number);
            }
        });

        RunRecord { arrivals, runs }
    }
}

impl RunRecord {
    pub async fn await_arrival(&mut self, number: u32) {
        let arrival = tokio::time::timeout(JobPair::DEADLINE, self.arrivals.recv()).await;

        assert_eq!(arrival, Ok(Some(number)));
    }

    pub fn numbers(&self) -> Vec<u32> {
        self.runs.lock().expect("the runs are readable").clone()
    }
}
