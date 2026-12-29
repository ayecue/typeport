use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Wake, Waker};

use duplex_channel::{ChannelFact, ChannelObserver, ChannelObserverFactory, ChannelOccupancy};
use duplex_core::{ErrorCode, Role};
use duplex_transport::{
    CompletionMode, EventKind, EventSink, EventSinkFactory, HandshakeState, RouteEvents,
    TransportEnd, TransportFact, TransportGauges, TransportObserver, TransportObserverFactory,
};

#[derive(Debug)]
pub struct ReentrantFactory;

impl TransportObserverFactory for ReentrantFactory {
    fn create(&self, _: CompletionMode, _: bool) -> Rc<dyn TransportObserver> {
        Rc::new(ReentrantRecorder::default())
    }
}

#[derive(Default)]
pub struct ReentrantRecorder {
    pub on_receive: Cell<Option<Box<dyn FnOnce()>>>,
    pub received: Cell<u32>,
}

impl TransportObserver for ReentrantRecorder {
    fn record(&self, fact: TransportFact) {
        if let TransportFact::Received(_) = fact {
            self.received.update(|count| count + 1);
            if let Some(callback) = self.on_receive.take() {
                callback();
            }
        }
    }

    fn begin_end(&self, _: TransportEnd, _: TransportGauges) {}

    fn finish(&self) {}
}

#[derive(Clone, Debug)]
pub struct PanickingCollector {
    calls: Arc<Mutex<Vec<&'static str>>>,
    failures: &'static [&'static str],
}

impl PanickingCollector {
    pub fn new(failures: &'static [&'static str]) -> Self {
        Self {
            calls: Arc::default(),
            failures,
        }
    }

    pub fn record_call(&self, name: &'static str) {
        self.calls.lock().unwrap().push(name);
        if self.failures.contains(&name) {
            std::panic::panic_any(name);
        }
    }

    pub fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }
}

impl TransportObserverFactory for PanickingCollector {
    fn create(&self, _: CompletionMode, _: bool) -> Rc<dyn TransportObserver> {
        Rc::new(self.clone())
    }
}

impl TransportObserver for PanickingCollector {
    fn record(&self, fact: TransportFact) {
        if fact == TransportFact::WriteFailure {
            self.record_call("write failed");
        }
    }

    fn begin_end(&self, _: TransportEnd, _: TransportGauges) {
        self.record_call("transport begin");
    }

    fn finish(&self) {
        self.record_call("transport finish");
    }
}

impl ChannelObserverFactory for PanickingCollector {
    fn create(&self, _: u32, _: Role) -> Rc<dyn ChannelObserver> {
        Rc::new(self.clone())
    }
}

impl ChannelObserver for PanickingCollector {
    fn record(&self, fact: ChannelFact) {
        match fact {
            ChannelFact::Retired => self.record_call("retired"),
            ChannelFact::OverloadClosed => self.record_call("overload closed"),
            _ => {}
        }
    }

    fn begin_end(&self, _: ErrorCode, _: ChannelOccupancy) {
        self.record_call("channel begin");
    }

    fn finish(&self) {
        self.record_call("channel finish");
    }
}

impl EventSinkFactory for PanickingCollector {
    fn create(&self) -> Rc<dyn EventSink> {
        Rc::new(self.clone())
    }
}

impl EventSink for PanickingCollector {
    fn bind(self: Rc<Self>, _: u32, _: Role) -> Box<dyn RouteEvents> {
        Box::new((*self).clone())
    }

    fn begin_end(&self, _: TransportEnd) {
        self.record_call("events begin");
    }

    fn finish(&self) {
        self.record_call("events finish");
    }
}

impl RouteEvents for PanickingCollector {
    fn record(&self, _: HandshakeState, kind: EventKind) {
        match kind {
            EventKind::SessionEnd(_) => self.record_call("session ended"),
            EventKind::ChannelClosure(_) => self.record_call("channel closed"),
            _ => {}
        }
    }
}

thread_local! {
    static SAMPLE: Cell<Option<Box<dyn FnOnce()>>> = const { Cell::new(None) };
}

pub struct SamplingWaker;

impl SamplingWaker {
    pub fn create(sample: impl FnOnce() + 'static) -> Waker {
        SAMPLE.set(Some(Box::new(sample)));

        Waker::from(Arc::new(Self))
    }
}

impl Wake for SamplingWaker {
    fn wake(self: Arc<Self>) {
        panic!("the pending response woke before waker replacement");
    }
}

impl Drop for SamplingWaker {
    fn drop(&mut self) {
        SAMPLE.take().unwrap()();
    }
}
