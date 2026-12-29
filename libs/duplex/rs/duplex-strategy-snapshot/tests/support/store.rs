use duplex_strategy::{DeliveryError, FrameId, FrameStorage};

/// Grants each stored frame a new handle and records the handle it replaces.
#[derive(Default)]
pub struct StoreRecorder {
    pub stores: Vec<(Option<FrameId>, FrameId)>,
    pub failure: Option<DeliveryError>,
}

impl FrameStorage for StoreRecorder {
    fn store(&mut self, previous: Option<FrameId>) -> Result<FrameId, DeliveryError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }

        let handle = FrameId::allocate()?;

        self.stores.push((previous, handle));

        Ok(handle)
    }
}
