use std::time::Duration;

use duplex_strategy::{BindingId, Delivery, DeliveryError, FrameId, Offer, Selection, Strategy};
use duplex_strategy_snapshot::{DeliveryPolicy, SnapshotLimits, SnapshotOptions, Snapshots};

use super::admission::RecordingAdmission;

pub struct SnapshotFixture {
    pub snapshots: Snapshots,
    pub binding: BindingId,
    pub admission: RecordingAdmission,
}

impl SnapshotFixture {
    pub const LIMITS: SnapshotLimits = SnapshotLimits {
        keys: 3,
        bytes: 100,
        update_bytes: 50,
    };
    pub const MANUAL: SnapshotOptions = SnapshotOptions {
        limits: Self::LIMITS,
        interval: None,
        max_age: Duration::from_millis(100),
    };
    pub const TIMED: SnapshotOptions = SnapshotOptions {
        interval: Some(Duration::from_millis(40)),
        ..Self::MANUAL
    };

    pub fn new(options: SnapshotOptions) -> Self {
        Self::with_strategy(Snapshots::new(Self::LIMITS), options)
    }

    pub fn with_policy(policy: DeliveryPolicy) -> Self {
        Self::with_strategy(Snapshots::with_policy(Self::LIMITS, policy), Self::MANUAL)
    }

    fn with_strategy(mut snapshots: Snapshots, options: SnapshotOptions) -> Self {
        let binding = BindingId::allocate().unwrap();

        snapshots.bind(binding, options).unwrap();

        Self {
            snapshots,
            binding,
            admission: RecordingAdmission::default(),
        }
    }

    pub fn add_binding(&mut self, options: SnapshotOptions) -> BindingId {
        let binding = BindingId::allocate().unwrap();

        self.snapshots.bind(binding, options).unwrap();

        binding
    }

    /// Returns the handle of the stored frame.
    pub fn offer(&mut self, key: u32, bytes: usize, now: u64) -> Result<FrameId, DeliveryError> {
        self.offer_to(self.binding, key, bytes, now)
    }

    pub fn offer_to(
        &mut self,
        binding: BindingId,
        key: u32,
        bytes: usize,
        now: u64,
    ) -> Result<FrameId, DeliveryError> {
        let offer = Offer {
            binding,
            key,
            bytes,
            now: Duration::from_millis(now),
        };

        self.snapshots.offer(offer, &mut self.admission)?;

        Ok(self.admission.stores.last().unwrap().1)
    }

    pub fn advance(&mut self, now: u64) -> Vec<FrameId> {
        let mut discarded = Vec::new();

        self.snapshots
            .advance(Duration::from_millis(now), &mut |handle| {
                discarded.push(handle);
            });

        discarded
    }

    pub fn flush(&mut self) {
        self.snapshots.flush(self.binding);
    }

    pub fn select_all(&mut self) -> Vec<FrameId> {
        let mut selected = Vec::new();

        self.snapshots.select(&mut |handle| {
            selected.push(handle);

            Selection::Accepted
        });

        selected
    }
}
