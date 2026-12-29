use super::WritePermit;
use crate::Driver;
use crate::endpoint::EndpointTransport;
use crate::keys::WriteWaiterKey;

impl<D: Driver> EndpointTransport<D> {
    pub fn has_waiting_writers(&self) -> bool {
        self.state().has_waiting_writers(None)
    }

    pub fn has_capacity(&self) -> bool {
        self.state().has_capacity() && self.reason().is_none()
    }

    pub fn has_item_capacity(&self) -> bool {
        self.state().has_item_capacity() && self.reason().is_none()
    }

    #[inline]
    pub fn can_resume_item(&self) -> bool {
        self.endpoint
            .id
            .get()
            .is_some_and(|id| self.state().can_resume_item(id))
            && self.reason().is_none()
    }

    pub fn reserve_write(&self) -> Option<WritePermit<'_, D>> {
        self.has_capacity().then(|| WritePermit::new(self))
    }

    pub fn reserve_item(&self) -> Option<WritePermit<'_, D>> {
        self.can_resume_item().then(|| WritePermit::new(self))
    }

    pub fn reserve_next(&self) -> Option<WritePermit<'_, D>> {
        let id = self.endpoint.id.get()?;

        (self.state().can_resume(id) && self.reason().is_none()).then(|| WritePermit::new(self))
    }

    pub fn grant_write(&self, key: WriteWaiterKey) {
        if let Some(id) = self.endpoint.id.get() {
            self.state().grant_write(id, key);
        }
    }

    pub fn release_write_grant(&self, key: Option<WriteWaiterKey>) -> bool {
        self.endpoint
            .id
            .get()
            .is_some_and(|id| self.state().release_write_grant(id, key))
    }

    pub fn request_capacity(&self) {
        if self.reason().is_none() {
            self.state().request_capacity();
        }
    }

    pub fn refresh_capacity(&self) {
        if self.endpoint.id.get().is_some() {
            self.state().refresh_capacity();
        }
    }
}
