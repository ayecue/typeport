use std::cell::{Cell, RefCell};

use duplex_core::{Capabilities, Protocol, Role};
use duplex_test_support::ManualScheduler;
use duplex_test_support::fixtures::calculator_provider::Calculation;
use duplex_test_support::frames::{AliasTable, Frame, Version};
use duplex_transport::{CompletionMode, Driver, StartError, Submission, WeakTransport};
use typecast_stream::OutboundRecord;

use super::CalculatorFixture;

type Start = Box<dyn FnOnce(WeakTransport<StartupDriver>) -> Result<(), StartError>>;

#[derive(Default)]
pub struct StartupDriver {
    scheduler: ManualScheduler,
    start: Cell<Option<Start>>,
    pub starts: Cell<usize>,
    pub ends: Cell<usize>,
    pub blocked: Cell<bool>,
    aliases: RefCell<AliasTable>,
    pub frames: RefCell<Vec<Frame>>,
}

impl StartupDriver {
    pub fn new(
        start: impl FnOnce(WeakTransport<Self>) -> Result<(), StartError> + 'static,
    ) -> Self {
        Self {
            start: Cell::new(Some(Box::new(start))),
            ..Self::default()
        }
    }

    pub fn open(receiver: &WeakTransport<Self>) {
        let frame = Frame::Open {
            id: 7,
            core: Version { major: 2, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            fingerprint: Calculation::VERSIONS[1].fingerprint,
            payload: Vec::new(),
        };

        receiver.receive(CalculatorFixture::create_batch(Role::Client, 0, vec![frame]).encode());
    }

    pub fn run_tasks(&self) {
        while self.scheduler.run_task() {}
    }
}

impl Driver for StartupDriver {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Tracked;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        self.starts.update(|count| count + 1);

        self.start.take().map_or(Ok(()), |start| start(receiver))
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn is_writable(&self) -> bool {
        !self.blocked.get()
    }

    fn submit(&self, record: OutboundRecord, _: u64) -> Submission {
        assert!(self.is_writable());
        assert_eq!(self.starts.get(), 1);
        assert_eq!(self.ends.get(), 0);
        for slice in self.aliases.borrow_mut().read(record.as_slice()) {
            self.frames.borrow_mut().extend(slice.frames);
        }

        Submission::Complete
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn handle_end(&self) {
        self.ends.update(|count| count + 1);
    }
}
