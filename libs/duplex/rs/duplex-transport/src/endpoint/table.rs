use std::cell::RefCell;
use std::rc::Rc;

use slotmap::SlotMap;

use super::Endpoint;
use super::registration::Registration;
use crate::definition::Role;
use crate::keys::EndpointId;

#[derive(Default)]
pub(crate) struct EndpointTable(RefCell<SlotMap<EndpointId, Registration>>);

impl EndpointTable {
    pub(crate) fn count(&self) -> Result<usize, crate::Busy> {
        self.0
            .try_borrow()
            .map(|entries| entries.len())
            .map_err(|_| crate::Busy)
    }

    pub(crate) fn needs_capacity(&self, except: Option<EndpointId>, batch_limit: usize) -> bool {
        self.0.borrow().iter().any(|(id, entry)| {
            Some(id) != except
                && entry.endpoint.needs_capacity()
                && entry.endpoint.batch_size() <= batch_limit
        })
    }

    pub(crate) fn attach<E: Endpoint + 'static>(
        &self,
        channel: u32,
        role: Role,
        endpoint: impl FnOnce(EndpointId) -> Rc<E>,
    ) -> Rc<E> {
        assert!(
            self.find(channel, role).is_none(),
            "the transport already has a {role:?} of the channel {channel}"
        );

        let mut new_endpoint = None;

        self.0.borrow_mut().insert_with_key(|handle| {
            let endpoint = endpoint(handle);

            new_endpoint = Some(Rc::clone(&endpoint));

            Registration {
                channel,
                role,
                endpoint,
            }
        });

        new_endpoint.expect("the endpoint was just attached")
    }

    pub(crate) fn detach(&self, handle: EndpointId) -> Option<Rc<dyn Endpoint>> {
        self.0
            .borrow_mut()
            .remove(handle)
            .map(|registration| registration.endpoint)
    }

    pub(crate) fn find(&self, channel: u32, role: Role) -> Option<Rc<dyn Endpoint>> {
        self.0
            .borrow()
            .values()
            .find(|entry| (entry.channel, entry.role) == (channel, role))
            .map(|entry| Rc::clone(&entry.endpoint))
    }

    pub(crate) fn endpoint(&self, handle: EndpointId) -> Option<Rc<dyn Endpoint>> {
        self.0
            .borrow()
            .get(handle)
            .map(|entry| Rc::clone(&entry.endpoint))
    }

    pub(crate) fn collect_endpoints(&self) -> Vec<Rc<dyn Endpoint>> {
        self.0
            .borrow()
            .values()
            .map(|entry| Rc::clone(&entry.endpoint))
            .collect()
    }
}
