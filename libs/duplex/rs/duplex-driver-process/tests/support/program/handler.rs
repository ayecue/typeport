use std::io;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use duplex_core::{Channel, NextMessage, Responder, StreamResponder};
use duplex_driver_process::{HandlerError, HandlerThread};
use duplex_driver_stream::StreamDriver;
use duplex_tokio::LocalCaller;

use crate::thread_state::ThreadState;
use crate::work_provider::{
    Abort, Block, Count, CountReport, Environment, Exit, LastCount, Panic, Print, Relay,
    RelayReport, Spawn, Stderr, Variable, Wait, WorkFailure, Worker, WorkerChannel, WorkerRouter,
};

pub type WorkerChannelOf = Channel<Worker, StreamDriver>;

pub struct WorkHandler {
    thread: HandlerThread<ThreadState>,
    last_count: Arc<Mutex<CountReport>>,
}

impl WorkHandler {
    const COUNT_BUFFER: usize = 4;
    const RELAY_BUFFER: usize = 8;

    pub fn start(relay: LocalCaller<WorkerChannelOf>) -> io::Result<Self> {
        let last_count = Arc::new(Mutex::new(CountReport {
            last_item: 0,
            has_cancellation: false,
        }));
        let thread_count = Arc::clone(&last_count);
        let thread = HandlerThread::start("work", move || ThreadState {
            call_count: 0,
            relay,
            last_count: thread_count,
        })?;

        Ok(Self { thread, last_count })
    }

    /// Tests synchronize on the `block` standard-error line.
    fn block(milliseconds: u32) {
        eprintln!("block");
        if milliseconds == 0 {
            loop {
                std::thread::park();
            }
        }

        std::thread::sleep(Duration::from_millis(u64::from(milliseconds)));
    }

    #[cfg(unix)]
    fn create_sleeper() -> Command {
        let mut command = Command::new("sleep");

        command.arg("30");

        command
    }

    #[cfg(windows)]
    fn create_sleeper() -> Command {
        let mut command = Command::new("ping");

        command.args(["-n", "30", "127.0.0.1"]);

        command
    }
}

impl WorkerRouter for WorkHandler {
    fn handle_exit(&self, message: Exit, _responder: Responder<bool>, _next: NextMessage<Exit>) {
        std::process::exit(i32::from(message.exit_code));
    }

    fn handle_abort(
        &self,
        _message: Abort,
        _responder: Responder<bool>,
        _next: NextMessage<Abort>,
    ) {
        std::process::abort();
    }

    fn handle_panic(
        &self,
        message: Panic,
        responder: Responder<bool, WorkFailure>,
        _next: NextMessage<Panic>,
    ) {
        assert!(
            message.on_handler_thread,
            "the worker panics on the transport's thread"
        );
        self.thread
            .respond(responder, |_| -> Result<bool, WorkFailure> {
                panic!("the worker panics on the handler thread");
            });
    }

    fn handle_print(
        &self,
        message: Print<'static>,
        responder: Responder<String>,
        _next: NextMessage<Print<'static>>,
    ) {
        println!("{}", message.text);
        responder.respond(message.text.into_owned());
    }

    fn handle_environment(
        &self,
        _message: Environment,
        responder: Responder<Vec<Variable>>,
        _next: NextMessage<Environment>,
    ) {
        responder.respond(
            std::env::vars_os()
                .map(|(name, value)| Variable {
                    name: name.to_string_lossy().into_owned(),
                    value: value.to_string_lossy().into_owned(),
                })
                .collect(),
        );
    }

    fn handle_stderr(
        &self,
        message: Stderr<'static>,
        _responder: Responder<bool>,
        _next: NextMessage<Stderr<'static>>,
    ) {
        for _ in 0..message.count {
            eprint!("{}", message.text);
        }

        std::process::exit(0);
    }

    #[expect(
        clippy::zombie_processes,
        reason = "the test ends the sleeper with the worker's tree, and the sleeper's new parent reaps it"
    )]
    fn handle_spawn(&self, _message: Spawn, responder: Responder<u32>, _next: NextMessage<Spawn>) {
        let sleeper = Self::create_sleeper()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the sleeper starts");

        responder.respond(sleeper.id());
    }

    fn handle_block(
        &self,
        message: Block,
        responder: Responder<u32, WorkFailure>,
        _next: NextMessage<Block>,
    ) {
        if !message.on_handler_thread {
            Self::block(message.milliseconds);
            responder.respond(0);

            return;
        }

        self.thread.respond(responder, move |state| {
            Self::block(message.milliseconds);
            state.call_count += 1;

            Ok(state.call_count)
        });
    }

    fn handle_count(
        &self,
        message: Count,
        responder: StreamResponder<(), (), u32, WorkFailure>,
        _next: NextMessage<Count>,
    ) {
        self.thread
            .stream(responder, Self::COUNT_BUFFER, move |state, items| {
                let report = |count, has_cancellation| {
                    *state.last_count.lock().expect("the report is readable") = CountReport {
                        last_item: count,
                        has_cancellation,
                    };
                };

                for number in 1..=message.to {
                    if items.send(number).is_err() {
                        report(number - 1, items.has_cancellation());

                        return Ok(());
                    }

                    report(number, false);
                }

                Ok(())
            });
    }

    fn handle_last_count(
        &self,
        _message: LastCount,
        responder: Responder<CountReport>,
        _next: NextMessage<LastCount>,
    ) {
        responder.respond(*self.last_count.lock().expect("the report is readable"));
    }

    fn handle_relay(
        &self,
        message: Relay,
        responder: Responder<RelayReport, WorkFailure>,
        _next: NextMessage<Relay>,
    ) {
        self.thread.respond(responder, move |state| {
            let mut waits =
                state
                    .relay
                    .call_stream(Self::RELAY_BUFFER, move |channel, sink| async move {
                        let mut waits = channel
                            .send_wait(&Wait {
                                count: message.count,
                            })
                            .map_err(|_| WorkFailure::Refusal)?;

                        while let Some(item) = waits.next().await {
                            sink.send(item.map_err(|_| WorkFailure::Refusal)?)
                                .await
                                .map_err(|_| WorkFailure::Refusal)?;
                        }

                        waits.end().await.map_err(|_| WorkFailure::Refusal)
                    });
            let items = (&mut waits).collect();
            let end = waits.finish_sync().map_err(|_| WorkFailure::Refusal)??;

            Ok(RelayReport { items, end })
        });
    }
}

impl TryFrom<HandlerError> for WorkFailure {
    type Error = HandlerError;

    fn try_from(error: HandlerError) -> Result<Self, HandlerError> {
        Ok(match error {
            HandlerError::Panic(_) => Self::Panic,
            HandlerError::ThreadEnd => Self::ThreadEnd,
        })
    }
}
