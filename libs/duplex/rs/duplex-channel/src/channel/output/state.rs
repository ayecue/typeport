use std::rc::Rc;

use duplex_transport::Driver;
use duplex_transport::endpoint::{EndpointTransport, Teardown, WeakEndpoint};

use super::{ChannelCapacity, ControlOutput, ExchangeFrameQueue};

#[derive(Default)]
pub(in crate::channel) struct ChannelOutput {
    pub(super) batch: std::cell::OnceCell<duplex_strategy::BatchPolicy>,
    controls: ControlOutput,
    pub(super) capacity: ChannelCapacity,
    pub(super) exchange_frames: ExchangeFrameQueue,
}

impl ChannelOutput {
    pub(in crate::channel) fn install_batch_policy(&self, policy: duplex_strategy::BatchPolicy) {
        self.batch
            .set(policy)
            .expect("one batch policy per attachment");
    }

    pub(in crate::channel) fn controls(&self) -> &ControlOutput {
        &self.controls
    }

    pub(in crate::channel) fn capacity(&self) -> &ChannelCapacity {
        &self.capacity
    }

    pub(in crate::channel) fn exchange_frames(&self) -> &ExchangeFrameQueue {
        &self.exchange_frames
    }

    pub(in crate::channel) fn has_pending_output(
        &self,
        has_active_session: bool,
        queued_count: usize,
    ) -> bool {
        self.controls.has_pending()
            || self.capacity.has_deferred_responses()
            || !self.exchange_frames.is_empty()
            || (has_active_session && queued_count > 0)
    }

    pub(in crate::channel) fn needs_capacity(
        &self,
        has_active_session: bool,
        queued_count: usize,
    ) -> bool {
        self.has_pending_output(has_active_session, queued_count)
            || self.capacity.has_write_wakers()
    }

    pub(in crate::channel) fn request_capacity<D: Driver>(&self, transport: &EndpointTransport<D>) {
        self.capacity.request_capacity();
        transport.request_capacity();
    }

    pub(in crate::channel) fn cancel_handshake_retry<D: Driver>(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
    ) {
        if self.controls.take_handshake().is_some()
            && let Some(transport) = transport.upgrade()
        {
            transport.refresh_capacity();
        }
    }

    pub(in crate::channel) fn detach_after_close<D: Driver>(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
    ) {
        if let Some(transport) = transport.upgrade()
            && (!self.controls.has_pending_close() || transport.reason().is_some())
        {
            let mut teardown = Teardown::default();

            teardown.run(|| transport.flush_all());
            teardown.run(|| transport.detach());
            teardown.finish();
        }
    }
}
