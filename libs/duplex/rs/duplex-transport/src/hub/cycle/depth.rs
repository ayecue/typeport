use crate::hub::HubState;

#[must_use]
pub(crate) struct CycleDepth<'h>(&'h HubState);

impl<'h> CycleDepth<'h> {
    pub(in crate::hub) fn enter(hub: &'h HubState) -> Self {
        hub.increment_depth();

        Self(hub)
    }
}

impl Drop for CycleDepth<'_> {
    fn drop(&mut self) {
        self.0.exit_cycle();
    }
}
