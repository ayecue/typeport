use tokio::sync::{mpsc, oneshot};

use crate::exchange::{ItemWriter, StreamResponder};
use crate::handler::{HandlerError, Outcome, ResponderSlot};

pub(in crate::handler) struct ResponseRelay<E, I, F> {
    responder: ResponderSlot<StreamResponder<(), E, I, F>>,
    writer: Option<ItemWriter<E, I, F>>,
    has_cancellation: bool,
}

impl<E, I, F> ResponseRelay<E, I, F>
where
    E: 'static,
    F: TryFrom<HandlerError, Error = HandlerError> + 'static,
{
    pub(in crate::handler) fn new(responder: ResponderSlot<StreamResponder<(), E, I, F>>) -> Self {
        Self {
            responder,
            writer: None,
            has_cancellation: false,
        }
    }

    fn take_responder(&self) -> Option<StreamResponder<(), E, I, F>> {
        self.responder.borrow_mut().take()
    }

    pub(in crate::handler) async fn run(
        mut self,
        mut items: mpsc::Receiver<I>,
        mut outcome: oneshot::Receiver<Outcome<E, F>>,
    ) {
        let outcome = loop {
            let item = tokio::select! {
                biased;
                item = items.recv() => item,
                outcome = &mut outcome => {
                    while let Ok(item) = items.try_recv() {
                        self.write(item, &mut items).await;
                    }

                    break outcome;
                }
            };

            match item {
                Some(item) => self.write(item, &mut items).await,
                None => break outcome.await,
            }
        };

        if self.has_cancellation {
            return;
        }

        match HandlerError::resolve(outcome.unwrap_or(Err(HandlerError::ThreadEnd))) {
            Some(Ok(end)) => match self.writer.take() {
                Some(writer) => writer.end(end),
                None => {
                    if let Some(responder) = self.take_responder() {
                        responder.start_items().end(end);
                    }
                }
            },
            Some(Err(failure)) => self.fail(failure),
            None => {}
        }
    }

    async fn write(&mut self, item: I, items: &mut mpsc::Receiver<I>) {
        if self.has_cancellation {
            return;
        }

        let writer = match &mut self.writer {
            Some(writer) => writer,
            None => match self.take_responder() {
                Some(responder) => self.writer.insert(responder.start_items()),
                None => return,
            },
        };

        if writer.send(item).await.is_err() {
            self.has_cancellation = true;
            items.close();
        }
    }

    fn fail(&mut self, failure: F) {
        if let Some(writer) = self.writer.take() {
            writer.fail(failure);
        } else if let Some(responder) = self.take_responder() {
            responder.fail(failure);
        }
    }
}
