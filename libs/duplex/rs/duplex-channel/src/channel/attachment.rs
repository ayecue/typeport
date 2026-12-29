use std::rc::Rc;

use duplex_core::definition::ErrorCode;
use duplex_core::{Peer, Protocol, Side};
use duplex_transport::endpoint::{EndpointTransport, Teardown};
use duplex_transport::{Driver, Transport};

use super::endpoint::ChannelEndpoint;
use super::options::ChannelOptions;
use super::{ChannelEmitter, HandlerTable};
use crate::endpoint::{AttachError, EndpointPolicy, ValidationSettings};

pub(crate) struct Attachment<P: Peer, D: Driver> {
    transport: EndpointTransport<D>,
    endpoint: Rc<ChannelEndpoint<P, D>>,
}

impl<P: Peer, D: Driver> Attachment<P, D> {
    pub(crate) fn attach(
        transport: &Transport<D>,
        options: ChannelOptions,
        batch: Option<duplex_strategy::BatchPolicy>,
        validation: ValidationSettings,
        policy: Box<dyn EndpointPolicy<P>>,
        events: ChannelEmitter,
        handlers: HandlerTable<P>,
    ) -> Result<Rc<Self>, AttachError> {
        const {
            assert!(
                D::CAPABILITIES.supports(P::Side::ROLE, <P::Protocol as Protocol>::REQUIRES),
                "the driver's transports can't carry the protocol's channels"
            );
        }

        let (access, endpoint) =
            ChannelEndpoint::attach(transport, options, validation, policy, events, handlers)?;

        if let Some(policy) = batch {
            endpoint.install_batch_policy(policy);
        }

        Ok(Rc::new(Self {
            transport: access,
            endpoint,
        }))
    }

    pub(crate) fn schedule_start(&self) {
        self.endpoint.schedule_start(&self.transport);
    }

    pub(super) fn access(&self) -> &EndpointTransport<D> {
        &self.transport
    }

    pub(super) fn endpoint(&self) -> &ChannelEndpoint<P, D> {
        &self.endpoint
    }
}

impl<P: Peer, D: Driver> Drop for Attachment<P, D> {
    fn drop(&mut self) {
        let mut teardown = Teardown::default();

        teardown.run(|| self.endpoint.close(ErrorCode::ClosedChannel));
        teardown.run(|| self.endpoint.detach_after_close());
        teardown.finish();
    }
}
