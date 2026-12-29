use duplex_core::Capabilities;
use duplex_test_support::ManualScheduler;
use duplex_transport::{CompletionMode, Driver, StartError, Submission, WeakTransport};
use typecast_stream::OutboundRecord;

#[derive(Default)]
pub struct TestDriver(ManualScheduler);

impl Driver for TestDriver {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Untracked;

    fn start(&self, _: WeakTransport<Self>) -> Result<(), StartError> {
        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "test"
    }

    fn submit(&self, _: OutboundRecord, _: u64) -> Submission {
        Submission::Untracked
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.0
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }
}
