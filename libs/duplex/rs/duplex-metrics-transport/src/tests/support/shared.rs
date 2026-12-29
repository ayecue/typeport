use duplex_transport::{GaugeSource, TransportGauges};

pub struct TestGauges {
    gauges: TransportGauges,
}

impl TestGauges {
    pub fn create(reserved_bytes: usize) -> Self {
        Self {
            gauges: Self::create_gauges(reserved_bytes),
        }
    }

    pub fn create_gauges(reserved_bytes: usize) -> TransportGauges {
        TransportGauges {
            ordered_bytes: Ok(10),
            strategy_bytes: Ok(20),
            reserved_bytes,
            submission_pending: false,
            waiting_for_capacity: false,
            reads_paused: false,
            ready_dispatch: Ok(1),
            attached_channels: Ok(2),
        }
    }
}

impl GaugeSource<TransportGauges> for TestGauges {
    fn gauges(&self, _detailed: bool) -> TransportGauges {
        self.gauges
    }
}
