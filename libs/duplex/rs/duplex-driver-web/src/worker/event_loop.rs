use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::rc::Rc;
use std::task::{Poll, Waker};

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::MessageChannel;

struct QueuedTask {
    has_run: Rc<Cell<bool>>,
    waker: Rc<RefCell<Waker>>,
}

/// `MessageChannel` turns run before timer callbacks.
pub struct EventLoop {
    channel: MessageChannel,
    turns: RefCell<VecDeque<QueuedTask>>,
    _message_listener: Closure<dyn FnMut()>,
}

thread_local! {
    static EVENT_LOOP: Option<EventLoop> = EventLoop::new();
}

impl EventLoop {
    pub fn yield_now() -> impl Future<Output = ()> {
        let has_run = Rc::new(Cell::new(false));
        let mut waker: Option<Rc<RefCell<Waker>>> = None;

        poll_fn(move |context| {
            if has_run.get() {
                return Poll::Ready(());
            }

            if let Some(waker) = &waker {
                waker.borrow_mut().clone_from(context.waker());

                return Poll::Pending;
            }

            let turn = QueuedTask {
                has_run: Rc::clone(&has_run),
                waker: Rc::new(RefCell::new(context.waker().clone())),
            };

            waker = Some(Rc::clone(&turn.waker));

            let was_queued = EVENT_LOOP.with(|event_loop| {
                event_loop
                    .as_ref()
                    .is_some_and(|event_loop| event_loop.queue(turn))
            });

            if was_queued {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
    }

    fn new() -> Option<Self> {
        let channel = MessageChannel::new().ok()?;
        let on_message = Closure::<dyn FnMut()>::new(|| {
            let next_turn = EVENT_LOOP.with(|event_loop| {
                event_loop
                    .as_ref()
                    .and_then(|event_loop| event_loop.turns.borrow_mut().pop_front())
            });

            if let Some(turn) = next_turn {
                turn.has_run.set(true);
                turn.waker.borrow().wake_by_ref();
            }
        });

        channel
            .port1()
            .set_onmessage(Some(on_message.as_ref().unchecked_ref()));

        Some(Self {
            channel,
            turns: RefCell::new(VecDeque::new()),
            _message_listener: on_message,
        })
    }

    fn queue(&self, turn: QueuedTask) -> bool {
        if self.channel.port2().post_message(&JsValue::NULL).is_err() {
            return false;
        }

        self.turns.borrow_mut().push_back(turn);

        true
    }
}
