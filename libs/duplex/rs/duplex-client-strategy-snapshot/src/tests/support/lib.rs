use duplex_strategy::{DeliveryError, FrameId, FrameStorage};

#[derive(Default)]
pub struct StoreRecorder {
    pub stores: Vec<(Option<FrameId>, FrameId)>,
}

impl FrameStorage for StoreRecorder {
    fn store(&mut self, previous: Option<FrameId>) -> Result<FrameId, DeliveryError> {
        let handle = FrameId::allocate()?;

        self.stores.push((previous, handle));

        Ok(handle)
    }
}
