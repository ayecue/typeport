use std::cell::{Cell, OnceCell};

use duplex_core::Capabilities;
use duplex_test_support::ManualScheduler;
use duplex_transport::{
    CompletionMode, Driver, Security, SecurityRole, StartError, Submission, Transport,
    WeakTransport,
};
use typecast_stream::OutboundRecord;

use super::security::HandshakeDriver;

pub struct Initiator {
    transport: OnceCell<WeakTransport<Self>>,
    provider: Transport<HandshakeDriver>,
    clock: ManualScheduler,
    submitting: Cell<bool>,
    pub sequence: Cell<u64>,
    pub panic_sequence: Cell<Option<u64>>,
    pub blocked: Cell<bool>,
    pending: bool,
}

impl Initiator {
    pub fn new(pending: bool) -> Self {
        let provider = Transport::prepare_with_security(
            HandshakeDriver::default(),
            Security::new(SecurityRole::Responder),
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();

        Self {
            transport: OnceCell::new(),
            provider,
            clock: ManualScheduler::default(),
            submitting: Cell::default(),
            sequence: Cell::default(),
            panic_sequence: Cell::default(),
            blocked: Cell::default(),
            pending,
        }
    }

    pub fn connect(pending: bool) -> Transport<Self> {
        Transport::prepare_with_security(
            Self::new(pending),
            Security::new(SecurityRole::Initiator),
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap()
    }
}

impl Driver for Initiator {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Tracked;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        assert!(self.transport.set(receiver).is_ok());

        Ok(())
    }

    fn is_writable(&self) -> bool {
        !self.blocked.get()
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.clock
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        assert!(self.is_writable());
        assert!(!self.submitting.replace(true));
        self.sequence.set(sequence);
        assert!(self.panic_sequence.get() != Some(sequence), "handshake");
        self.provider.downgrade().receive(batch.into_vec());
        if self.sequence.get() == 1 {
            self.transport
                .get()
                .unwrap()
                .receive(self.provider.driver().batch());
        }

        self.submitting.set(false);

        if self.pending {
            Submission::Pending
        } else {
            Submission::Complete
        }
    }
}
