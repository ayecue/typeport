use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use duplex_channel::{ChannelOccupancy, ObservedChannel};
use duplex_transport::{GaugeSource, HandshakeState, Observation};

pub struct TestGauges {
    occupancy: ChannelOccupancy,
    calls: RefCell<Vec<bool>>,
}

impl TestGauges {
    pub fn create(occupancy: ChannelOccupancy) -> Self {
        Self {
            occupancy,
            calls: RefCell::new(Vec::new()),
        }
    }

    pub fn occupancy(inbound: usize) -> ChannelOccupancy {
        ChannelOccupancy {
            handshake_state: Ok(HandshakeState::Success),
            preconnection_messages: Ok(0),
            outbound_requests: Ok(1),
            inbound_requests: Ok(inbound),
            awaiting_credit: None,
        }
    }

    pub fn calls(&self) -> Vec<bool> {
        self.calls.borrow().clone()
    }
}

impl GaugeSource<ChannelOccupancy> for TestGauges {
    fn gauges(&self, detailed: bool) -> ChannelOccupancy {
        self.calls.borrow_mut().push(detailed);

        self.occupancy
    }
}

pub struct TestChannel {
    recorder: Rc<dyn Any>,
    owner: Weak<dyn GaugeSource<ChannelOccupancy>>,
    present: bool,
}

impl TestChannel {
    pub fn create(
        recorder: Rc<dyn Any>,
        owner: Weak<dyn GaugeSource<ChannelOccupancy>>,
        present: bool,
    ) -> Self {
        Self {
            recorder,
            owner,
            present,
        }
    }
}

impl ObservedChannel for TestChannel {
    fn observation(&self) -> Option<Observation<ChannelOccupancy>> {
        self.present.then(|| Observation {
            recorder: Rc::clone(&self.recorder),
            owner: self.owner.clone(),
        })
    }
}
