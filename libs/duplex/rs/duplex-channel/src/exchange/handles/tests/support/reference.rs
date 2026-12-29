use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use duplex_transport::Error;
use duplex_transport::frame::{MessageSegment, Rejection};
use slotmap::SlotMap;
use typecast_binary::Binary;

use crate::codec::{Body, Payload, ValueCodec};
use crate::exchange::handles::{IncomingExchange, OutgoingExchange};
use crate::exchange::{
    Event, ExchangeInput, ExchangeIo, ExchangeLifetime, ExchangeOutput, ItemSource, ResponseOutput,
};
use crate::keys::EntryId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LifecycleCall {
    Release,
    ReleaseInput,
    ReleaseOutput,
    CancelMessage,
    CancelWriteWait,
    FailInput,
    FinishResponse(MessageSegment),
    Respond(MessageSegment),
    Reject,
    WriteStream(MessageSegment),
}

#[derive(Default)]
pub(super) struct FakeExchangeIo {
    calls: RefCell<Vec<LifecycleCall>>,
    outcome_events: RefCell<VecDeque<Event>>,
    stream_events: RefCell<VecDeque<Event>>,
    complete: Cell<bool>,
    response_ready: Cell<bool>,
}

impl FakeExchangeIo {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(Self {
            response_ready: Cell::new(true),
            ..Self::default()
        })
    }

    pub(super) fn entry_id() -> EntryId {
        let mut map = SlotMap::with_key();

        map.insert(())
    }

    pub(super) fn outgoing(self: &Rc<Self>) -> OutgoingExchange {
        let io: Rc<dyn ExchangeIo> = Rc::clone(self) as Rc<dyn ExchangeIo>;

        OutgoingExchange {
            channel: Rc::downgrade(&io),
            message: Self::entry_id(),
        }
    }

    pub(super) fn incoming(self: &Rc<Self>) -> IncomingExchange {
        let io: Rc<dyn ExchangeIo> = Rc::clone(self) as Rc<dyn ExchangeIo>;

        IncomingExchange {
            channel: Rc::downgrade(&io),
            message: Self::entry_id(),
        }
    }

    pub(super) fn push_outcome(&self, event: Event) {
        self.outcome_events.borrow_mut().push_back(event);
    }

    pub(super) fn push_stream_event(&self, event: Event) {
        self.stream_events.borrow_mut().push_back(event);
    }

    pub(super) fn set_complete(&self, complete: bool) {
        self.complete.set(complete);
    }

    pub(super) fn calls(&self) -> Vec<LifecycleCall> {
        self.calls.borrow().clone()
    }

    pub(super) fn take_calls(&self) -> Vec<LifecycleCall> {
        std::mem::take(&mut *self.calls.borrow_mut())
    }

    pub(super) fn i64_codec() -> ValueCodec<i64> {
        ValueCodec::new::<Binary>(&typecast_core::StringLayout::Utf8)
    }

    pub(super) fn unit_codec() -> ValueCodec<()> {
        ValueCodec::new::<Binary>(&typecast_core::StringLayout::Utf8)
    }

    pub(super) fn never_codec() -> ValueCodec<std::convert::Infallible> {
        ValueCodec::new::<Binary>(&typecast_core::StringLayout::Utf8)
    }

    pub(super) fn encode_i64(value: i64) -> Body {
        let mut writer = typecast_binary::BinaryWriter::new();

        typecast_core::Encode::<Binary>::encode(&value, &mut writer).unwrap();

        Body::from_chunk(writer.into_bytes())
    }

    pub(super) fn poll_once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);

        future.poll(&mut context)
    }
}

impl ExchangeLifetime for FakeExchangeIo {
    fn release(&self, _id: EntryId) {
        self.calls.borrow_mut().push(LifecycleCall::Release);
    }

    fn release_input(&self, _id: EntryId) {
        self.calls.borrow_mut().push(LifecycleCall::ReleaseInput);
    }

    fn release_output(&self, _id: EntryId) {
        self.calls.borrow_mut().push(LifecycleCall::ReleaseOutput);
    }

    fn cancel_message(&self, _id: EntryId) {
        self.calls.borrow_mut().push(LifecycleCall::CancelMessage);
    }

    fn is_complete(&self, _id: EntryId) -> bool {
        self.complete.get()
    }
}

impl ExchangeInput for FakeExchangeIo {
    fn poll_outcome(&self, _id: EntryId, _context: &mut Context<'_>) -> Poll<Event> {
        match self.outcome_events.borrow_mut().pop_front() {
            Some(event) => Poll::Ready(event),
            None => Poll::Pending,
        }
    }

    fn poll_event(&self, _id: EntryId, _context: &mut Context<'_>) -> Poll<Event> {
        match self.stream_events.borrow_mut().pop_front() {
            Some(event) => Poll::Ready(event),
            None => Poll::Pending,
        }
    }

    fn fail_input(&self, _id: EntryId, _rejection: Rejection) {
        self.calls.borrow_mut().push(LifecycleCall::FailInput);
    }
}

impl ExchangeOutput for FakeExchangeIo {
    fn poll_stream_item(
        &self,
        _id: EntryId,
        _value: &dyn Payload,
        _context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_response_item(
        &self,
        _id: EntryId,
        _value: &dyn Payload,
        _context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_available(&self, _id: EntryId, _context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_open(&self, _id: EntryId, _context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn cancel_write_wait(&self, _id: EntryId) {
        self.calls.borrow_mut().push(LifecycleCall::CancelWriteWait);
    }

    fn write_stream(
        &self,
        _id: EntryId,
        segment: MessageSegment,
        _value: &dyn Payload,
    ) -> Result<(), Error> {
        self.calls
            .borrow_mut()
            .push(LifecycleCall::WriteStream(segment));

        Ok(())
    }

    fn write_items(&self, _id: EntryId, _items: &mut dyn ItemSource) -> Result<(), Error> {
        Ok(())
    }
}

impl ResponseOutput for FakeExchangeIo {
    fn poll_response_capacity(
        &self,
        _id: EntryId,
        _context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        if self.response_ready.get() {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    fn prepare_response_write(&self, _id: EntryId) -> bool {
        self.response_ready.get()
    }

    fn defer_response(&self, _id: EntryId, write: Box<dyn FnOnce()>) {
        write();
    }

    fn respond(
        &self,
        _id: EntryId,
        segment: MessageSegment,
        _value: &dyn Payload,
    ) -> Result<(), Error> {
        self.calls
            .borrow_mut()
            .push(LifecycleCall::Respond(segment));

        Ok(())
    }

    fn finish_response(
        &self,
        _id: EntryId,
        segment: MessageSegment,
        _value: &dyn Payload,
    ) -> Result<(), Error> {
        self.calls
            .borrow_mut()
            .push(LifecycleCall::FinishResponse(segment));

        Ok(())
    }

    fn reject(&self, _id: EntryId, _rejection: Rejection) {
        self.calls.borrow_mut().push(LifecycleCall::Reject);
    }
}
