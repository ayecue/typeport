use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::{Busy, Driver, Error, GaugeSource, Observation};

use super::ChannelEndpoint;
use crate::{ChannelFact, ChannelOccupancy};

impl<P: Peer, D: Driver> ChannelEndpoint<P, D> {
    pub(in crate::channel) fn observation(&self) -> Option<Observation<ChannelOccupancy>> {
        Some(Observation {
            recorder: self.lifecycle.monitor.as_ref()?.observer.clone()?,
            owner: self.this.clone(),
        })
    }

    pub(in crate::channel) fn record_error(&self, error: &Error) {
        if matches!(error, Error::Rejection(ErrorCode::Overload))
            && let Some(observer) = self
                .lifecycle
                .monitor
                .as_ref()
                .and_then(|monitor| monitor.observer.as_ref())
        {
            observer.publish(ChannelFact::OverloadReturned);
        }
    }
}

impl<P: Peer, D: Driver> GaugeSource<ChannelOccupancy> for ChannelEndpoint<P, D> {
    fn gauges(&self, detailed: bool) -> ChannelOccupancy {
        let monitor = self
            .lifecycle
            .monitor
            .as_ref()
            .expect("only monitored channels have readers");
        let mut gauges = ChannelOccupancy {
            handshake_state: self.output.controls().handshake_state(monitor.phase()),
            preconnection_messages: Err(Busy),
            outbound_requests: Err(Busy),
            inbound_requests: Err(Busy),
            awaiting_credit: detailed.then_some(Err(Busy)),
        };

        self.store.sample(&mut gauges);

        gauges
    }
}
