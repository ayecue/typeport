use crate::slot::PortSlot;

/// Completion and shutdown for a receiver whose driver runs in a separate task.
pub struct InputControl(pub(super) PortSlot);

impl InputControl {
    /// Release the current batch only after the destination driver confirms the write.
    pub fn acknowledge(&self) {
        self.0.acknowledge();
    }

    pub fn close_receiver(&self) {
        self.0.close_receiver();
    }

    pub fn seal(&self) {
        self.0.seal();
    }

    pub fn has_pending(&self) -> bool {
        self.0.has_pending()
    }

    pub fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}
