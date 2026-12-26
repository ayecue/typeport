use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_event_log::{EventLogExt, EventLogOptions};
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions};
use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
use duplex_provider::{Provider, ProviderChannel};
use duplex_test_support::ManualScheduler;
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::fixtures::tracking_provider::Tracker;
use duplex_transport::{Transport, TransportOptions};

use super::lifecycle::LifecycleDriver;

pub type Calculation = ProviderChannel<Calculator, LifecycleDriver>;
pub type Tracking = ProviderChannel<Tracker, LifecycleDriver>;

pub struct TeardownFixture;

impl TeardownFixture {
    pub fn create_configurations() -> [TransportOptions; 2] {
        let options = TransportOptions::new()
            .with_metrics()
            .with_logging(duplex_event_log::LogLevel::Information, 16)
            .unwrap();

        [TransportOptions::new(), options]
    }

    /// The calculator is attached first, so its callbacks run first.
    pub fn create_sessions(
        options: TransportOptions,
    ) -> (
        Transport<LifecycleDriver>,
        ManualScheduler,
        Calculation,
        Tracking,
    ) {
        let (transport, clock) =
            LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
        let config = ChannelOptions::without_health_checks();
        let config = if transport.metrics().is_some() {
            config.with_metrics()
        } else {
            config
        };
        let first = Provider::<Calculator, _>::new(&transport, config.clone())
            .listen()
            .unwrap();
        let second = Provider::<Tracker, _>::new(&transport, config)
            .listen()
            .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        transport.driver().open_calculator(7);
        transport.driver().open_tracking(9);
        LifecycleDriver::drain_tasks(&clock);
        assert!(first.connection().is_some());
        assert!(second.connection().is_some());

        (transport, clock, first, second)
    }

    pub fn catch(step: impl FnOnce()) -> Box<dyn Any + Send> {
        catch_unwind(AssertUnwindSafe(step)).expect_err("the panic reaches the caller")
    }

    pub fn assert_message(payload: &(dyn Any + Send), message: &str) {
        assert_eq!(payload.downcast_ref::<&str>(), Some(&message));
    }

    pub fn assert_monitoring(transport: &Transport<LifecycleDriver>, second: &Tracking) {
        if let Some(reader) = transport.metrics() {
            use duplex_core::ErrorCode;
            use duplex_metrics_transport::SampleState;

            assert_eq!(reader.read().state, SampleState::Ended);

            let sample = second.metrics().unwrap().read();

            assert_eq!(sample.state, duplex_metrics_channel::SampleState::Ended);
            assert_eq!(sample.close_reason, Some(ErrorCode::ConnectionLoss));
            assert_eq!((sample.sessions_started, sample.sessions_ended), (1, 1));
            assert_eq!(sample.overload_closes, 0);
        }

        if let Some(mut reader) = transport.take_log_reader() {
            use duplex_core::ErrorCode;
            use duplex_transport::EventKind;

            let events = reader.read(16);
            let closed = EventKind::ChannelClosed(ErrorCode::ConnectionLoss);

            assert_eq!(
                events.iter().filter(|event| event.kind == closed).count(),
                2
            );
            assert_eq!(
                events.last().unwrap().kind,
                EventKind::TransportEnded(transport.end_details().unwrap())
            );
        }
    }
}

pub struct PanicOnDrop;

impl Drop for PanicOnDrop {
    fn drop(&mut self) {
        panic!("payload drop");
    }
}
