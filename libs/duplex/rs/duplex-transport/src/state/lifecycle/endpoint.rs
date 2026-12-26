use std::rc::Rc;

use crate::definition::Role;
use crate::driver::Driver;
use crate::endpoint::Endpoint;
use crate::keys::EndpointId;
use crate::lifecycle::Teardown;
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn attach<E: Endpoint + 'static>(
        &self,
        channel: u32,
        role: Role,
        endpoint: impl FnOnce(EndpointId) -> Rc<E>,
    ) -> Rc<E> {
        assert!(
            self.reason().is_none(),
            "cannot attach to a closed transport"
        );
        assert!(
            D::CAPABILITIES.supports(role, duplex_core::Capabilities::NONE),
            "driver does not support the requested local role"
        );

        self.endpoints.attach(channel, role, endpoint)
    }

    pub(crate) fn has_endpoint(&self, channel: u32, role: Role) -> bool {
        self.endpoints.find(channel, role).is_some()
    }

    pub(crate) fn detach(&self, handle: EndpointId) {
        let endpoint = self.endpoints.detach(handle);
        let mut teardown = Teardown::default();

        teardown.run(|| {
            self.writer.release_writer(
                handle,
                self.dispatch.is_waiting_for_capacity(),
                &self.endpoints,
                || self.defer_capacity(),
            );
        });
        // Dropping the endpoint can run user code that panics or reenters the transport.
        teardown.run(|| drop(endpoint));
        teardown.finish();
    }

    pub(crate) fn resolve_endpoint(&self, handle: EndpointId) -> Option<Rc<dyn Endpoint>> {
        self.endpoints.endpoint(handle)
    }

    pub(crate) fn endpoints(&self) -> Vec<Rc<dyn Endpoint>> {
        self.endpoints.collect_endpoints()
    }

    pub(crate) fn close_endpoints(&self, teardown: &mut Teardown, close: impl Fn(&dyn Endpoint)) {
        for endpoint in self.endpoints() {
            teardown.run(|| close(&*endpoint));
            // The last reference can drop user handlers. Release it outside the unwinding of `close`.
            teardown.run(|| drop(endpoint));
        }
    }
}
