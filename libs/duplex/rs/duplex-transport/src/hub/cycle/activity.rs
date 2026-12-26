use crate::hub::HubState;

pub(super) struct Activity<'h>(&'h HubState);

impl<'h> Activity<'h> {
    pub(super) fn new(hub: &'h HubState) -> Self {
        Self(hub)
    }
}

impl Drop for Activity<'_> {
    fn drop(&mut self) {
        self.0.finish_activity();
    }
}
