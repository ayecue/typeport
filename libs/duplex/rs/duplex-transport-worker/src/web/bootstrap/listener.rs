use std::pin::Pin;
use std::task::{Context, Poll};

use futures_channel::mpsc;
use futures_core::Stream;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::MessageEvent;

use super::error::BootstrapError;
use super::ports::BootstrapMessage;
use super::scope::WorkerScope;
use crate::MessageTarget;

const MESSAGE: &str = "message";

pub(super) struct BootstrapSubscription {
    target: MessageTarget,
    listener: Closure<dyn Fn(MessageEvent)>,
}

impl BootstrapSubscription {
    pub(super) fn install(handle: impl Fn(BootstrapMessage) + 'static) -> Self {
        let target = js_sys::global().unchecked_into::<MessageTarget>();
        let listener = Closure::new(move |event: MessageEvent| {
            if let Some(message) = BootstrapMessage::read(event) {
                handle(message);
            }
        });
        let _ = target.add_event_listener_with_callback(MESSAGE, listener.as_ref().unchecked_ref());

        Self { target, listener }
    }
}

impl Drop for BootstrapSubscription {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(MESSAGE, self.listener.as_ref().unchecked_ref());
    }
}

/// Dropping the listener shuts down the scopes it hasn't yielded.
pub struct WorkerListener<H, E> {
    _subscription: BootstrapSubscription,
    receiver: mpsc::UnboundedReceiver<Result<WorkerScope<H>, BootstrapError<E>>>,
}

impl<H, E> WorkerListener<H, E> {
    pub(super) fn new(
        subscription: BootstrapSubscription,
        receiver: mpsc::UnboundedReceiver<Result<WorkerScope<H>, BootstrapError<E>>>,
    ) -> Self {
        Self {
            _subscription: subscription,
            receiver,
        }
    }
}

impl<H, E> Stream for WorkerListener<H, E> {
    type Item = Result<WorkerScope<H>, BootstrapError<E>>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.receiver).poll_next(context)
    }
}
