use std::rc::Rc;

use duplex_core::Capabilities;
use duplex_strategy::Strategy;

use crate::WeakTransport;
use crate::definition::{ErrorCode, Role};
use crate::driver::{CompletionMode, Driver, PreparedTransport};
use crate::error::Error;
use crate::lifecycle::Teardown;
#[cfg(feature = "security")]
use crate::security::Security;
use crate::state::TransportState;

pub struct Transport<D: Driver>(Rc<TransportState<D>>);

impl<D: Driver> Transport<D> {
    pub fn prepare(driver: D, options: crate::TransportOptions) -> PreparedTransport<D> {
        let state = Rc::new_cyclic(|this| TransportState::new(this.clone(), driver, options));

        state.register();

        PreparedTransport::new(Self(state))
    }

    #[cfg(feature = "security")]
    pub fn prepare_with_security(
        driver: D,
        security: Security,
        options: crate::TransportOptions,
    ) -> PreparedTransport<D> {
        let mut owner = Self::prepare(driver, options);

        owner.configure_security(security);

        owner
    }

    pub(crate) fn from_state(state: Rc<TransportState<D>>) -> Self {
        Self(state)
    }

    pub(crate) fn state(&self) -> &TransportState<D> {
        &self.0
    }

    pub fn end_reason(&self) -> Option<ErrorCode> {
        self.0.reason()
    }

    pub fn end_details(&self) -> Option<crate::TransportEnd> {
        self.0.end_details()
    }

    pub fn observation(&self) -> Option<crate::Observation<crate::TransportGauges>> {
        self.0.observation()
    }

    pub fn event_recorder(&self) -> Option<Rc<dyn std::any::Any>> {
        Some(self.0.event_sink()?)
    }

    pub fn driver(&self) -> &D {
        self.0.driver()
    }

    #[must_use]
    pub fn downgrade(&self) -> WeakTransport<D> {
        WeakTransport::new(Rc::downgrade(&self.0))
    }

    #[must_use]
    pub fn has_channel(&self, channel: u32, role: Role) -> bool {
        self.0.has_endpoint(channel, role)
    }

    pub fn close_all(&self, reason: ErrorCode) {
        let mut teardown = Teardown::default();

        self.0
            .close_endpoints(&mut teardown, |endpoint| endpoint.close(reason));
        teardown.run(|| self.0.flush_all());
        teardown.finish();
    }

    pub fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        if let Some(reason) = self.0.reason() {
            return Err(Error::ChannelEnd(reason));
        }

        if !D::CAPABILITIES.contains(Capabilities::PERSISTENT) {
            return Err(Error::Unavailable);
        }

        self.0.register_strategy(strategy)
    }

    /// Calls the registered strategy explicitly. Returns `Ok(None)` when absent
    /// and `Err(Busy)` during a strategy callback. Metric snapshots never call it.
    pub fn delivery_stats<S: Strategy>(&self) -> Result<Option<S::Stats>, crate::Busy> {
        self.0.delivery_stats::<S>()
    }

    /// Wait for local driver completion. The peer may still be processing the data.
    pub async fn drain(&self) -> Result<(), Error> {
        if D::COMPLETION == CompletionMode::Untracked {
            return Err(Error::Rejection(ErrorCode::UnhandledMessage));
        }

        let mut drain = self.0.drain();

        self.0.flush_all();

        std::future::poll_fn(|cx| {
            if let Some(reason) = self.0.reason() {
                return std::task::Poll::Ready(Err(Error::ChannelEnd(reason)));
            }

            if self.0.is_idle()
                && !self
                    .0
                    .endpoints()
                    .iter()
                    .any(|endpoint| endpoint.has_pending_output())
            {
                std::task::Poll::Ready(Ok(()))
            } else {
                drain.register(cx.waker());

                std::task::Poll::Pending
            }
        })
        .await
    }

    pub fn matches_security(&self, level: duplex_core::SecurityLevel, signed: bool) -> bool {
        self.0.matches_security(level, signed)
    }

    pub fn bind_events(&self, channel: u32, role: Role) -> Option<Box<dyn crate::RouteEvents>> {
        self.0.bind_events(channel, role)
    }
}

impl<D: Driver> Clone for Transport<D> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}
