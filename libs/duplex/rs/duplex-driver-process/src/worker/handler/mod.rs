mod dispatcher;
mod error;
mod job;
mod relay;
mod writer;

use std::cell::RefCell;
use std::io;
use std::rc::Rc;
use std::sync::mpsc as std_mpsc;

use dispatcher::Dispatcher;
use duplex_core::{Responder, StreamResponder};
use duplex_tokio::ThreadSetup;
pub use error::HandlerError;
use job::{Call, Job};
use relay::ResponseRelay;
use tokio::sync::{mpsc, oneshot};
use tokio::task;
pub use writer::ResponseWriter;

pub(super) type Outcome<T, F> = Result<Result<T, F>, HandlerError>;
/// The dispatcher's completion check and the response task share ownership of the responder.
pub(super) type ResponderSlot<R> = Rc<RefCell<Option<R>>>;

/// Handlers run sequentially on the named thread while the transport continues routing messages and responding to
/// health checks.
///
/// Calls run in arrival order, and completed exchanges are skipped. A running handler cannot be interrupted when its
/// channel closes. Dropping `HandlerThread` fails waiting calls with `HandlerError::ThreadEnd` and does not wait for the
/// current call.
pub struct HandlerThread<S: 'static> {
    dispatcher: Rc<Dispatcher<S>>,
}

impl<S: 'static> HandlerThread<S> {
    /// Returns after `create` runs on the new thread.
    ///
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn start(name: &str, create: impl FnOnce() -> S + Send + 'static) -> io::Result<Self> {
        let (calls, call_receiver) = std_mpsc::channel::<Call<S>>();
        let (finish_sender, finishes) = mpsc::unbounded_channel::<()>();

        ThreadSetup::spawn(name, move |setup| {
            let mut state = create();

            setup.succeed();
            for call in call_receiver {
                call(&mut state);
                if finish_sender.send(()).is_err() {
                    return;
                }
            }
        })?;

        let dispatcher = Rc::new(Dispatcher::new(calls));

        task::spawn_local(Dispatcher::release_finishes(
            Rc::downgrade(&dispatcher),
            finishes,
        ));

        Ok(Self { dispatcher })
    }

    /// Under `PanicPolicy::Continue`, a panic fails the call with `F::try_from(HandlerError::Panic(..))`.
    ///
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn respond<T, F>(
        &self,
        responder: Responder<T, F>,
        call: impl FnOnce(&mut S) -> Result<T, F> + Send + 'static,
    ) where
        T: Send + 'static,
        F: TryFrom<HandlerError, Error = HandlerError> + Send + 'static,
    {
        let (outcome_sender, outcome) = oneshot::channel::<Outcome<T, F>>();
        let responder = Rc::new(RefCell::new(Some(responder)));

        self.dispatcher.enqueue(Job {
            call: Box::new(move |state| {
                let _ = outcome_sender.send(HandlerError::catch(|| call(state)));
            }),
            is_complete: {
                let responder = Rc::clone(&responder);

                Box::new(move || {
                    responder
                        .borrow()
                        .as_ref()
                        .is_none_or(Responder::is_complete)
                })
            },
        });
        task::spawn_local(async move {
            let outcome = outcome.await.unwrap_or(Err(HandlerError::ThreadEnd));
            let Some(responder) = responder.borrow_mut().take() else {
                return;
            };

            match HandlerError::resolve(outcome) {
                Some(Ok(response)) => responder.respond(response),
                Some(Err(failure)) => responder.fail(failure),
                None => {}
            }
        });
    }

    /// `buffer` sets the channel capacity, with a minimum of one item.
    ///
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn stream<E, I, F>(
        &self,
        responder: StreamResponder<(), E, I, F>,
        buffer: usize,
        call: impl FnOnce(&mut S, &ResponseWriter<I>) -> Result<E, F> + Send + 'static,
    ) where
        E: Send + 'static,
        I: Send + 'static,
        F: TryFrom<HandlerError, Error = HandlerError> + Send + 'static,
    {
        let (outcome_sender, outcome) = oneshot::channel::<Outcome<E, F>>();
        let (item_queue, items) = mpsc::channel(buffer.max(1));
        let responder = Rc::new(RefCell::new(Some(responder)));

        self.dispatcher.enqueue(Job {
            call: Box::new(move |state| {
                let writer = ResponseWriter::new(item_queue);
                let outcome = HandlerError::catch(|| call(state, &writer));

                drop(writer);

                let _ = outcome_sender.send(outcome);
            }),
            is_complete: {
                let responder = Rc::clone(&responder);

                Box::new(move || {
                    responder
                        .borrow()
                        .as_ref()
                        .is_none_or(StreamResponder::is_complete)
                })
            },
        });
        task::spawn_local(ResponseRelay::new(responder).run(items, outcome));
    }
}

impl<S: 'static> Drop for HandlerThread<S> {
    fn drop(&mut self) {
        self.dispatcher.close();
    }
}
