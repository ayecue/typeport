use std::collections::VecDeque;
use std::task::{Context, Poll, Waker};

use super::ReceiveWindow;
use crate::exchange::Event;

pub(crate) struct InputHandle {
    next: Option<Event>,
    later: VecDeque<Event>,
    waker: Option<Waker>,
    is_complete: bool,
    window: ReceiveWindow,
}

impl InputHandle {
    pub(crate) fn new(window: ReceiveWindow) -> Self {
        Self {
            next: None,
            later: VecDeque::new(),
            waker: None,
            is_complete: false,
            window,
        }
    }

    pub(crate) fn push(&mut self, event: Event) -> Option<Waker> {
        if self.is_complete {
            return None;
        }

        if let Event::Item(body) = &event {
            self.window.record_receipt(body.len());
        }

        self.is_complete = event.ends();
        if self.next.is_none() && self.later.is_empty() {
            self.next = Some(event);
        } else {
            self.later.push_back(event);
        }

        self.waker.take()
    }

    pub(crate) fn poll(&mut self, context: &mut Context<'_>) -> Poll<Event> {
        match self.next.take().or_else(|| self.later.pop_front()) {
            Some(event) => Poll::Ready(event),
            None => {
                self.waker = Some(context.waker().clone());

                Poll::Pending
            }
        }
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.is_complete
    }

    pub(crate) fn start(&mut self) -> Option<u32> {
        self.window.start()
    }

    pub(crate) fn consume_item(&mut self) -> Option<u32> {
        if self.is_complete {
            return None;
        }

        self.window.consume_item()
    }
}
