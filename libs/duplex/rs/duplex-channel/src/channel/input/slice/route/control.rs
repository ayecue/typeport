use duplex_core::{ConnectionId, Peer, Side};
use duplex_transport::endpoint::Teardown;
use duplex_transport::frame::Control;
use duplex_transport::{Driver, Error};

use crate::channel::input::slice::SliceInput;
use crate::endpoint::DeferredInput;
use crate::keys::work::Work;

impl<P: Peer, D: Driver> SliceInput<'_, P, D> {
    pub(in crate::channel::input::slice) fn handle_control(
        &self,
        control: Control,
        connection: Option<ConnectionId>,
        core: u8,
    ) {
        if self.input.controls.is_closing() || self.input.controls.is_retiring() {
            if self.exchange.lifecycle.close_reason().is_none()
                && let Some(input) = DeferredInput::from_control(control, core, P::Side::ROLE)
            {
                (self.callbacks.defer)(input);
            }

            return;
        }

        let has_queued = self.transport.has_queued_work();

        if let (Control::Close { reason }, Some(id)) = (&control, connection)
            && self.exchange.lifecycle.is_current(id)
            && let Some(generation) = self.exchange.lifecycle.current_generation()
            && has_queued
        {
            let token = self
                .input
                .controls
                .record_remote_close(id, generation, *reason);

            let mut teardown = Teardown::default();

            teardown.run(|| {
                self.exchange
                    .store
                    .handles()
                    .cancel_inbound(&Error::ChannelEnd(*reason));
            });
            self.exchange.output.exchange_frames().clear();

            let responses = self
                .exchange
                .output
                .capacity()
                .take_all_deferred_responses();

            for response in responses.into_values() {
                teardown.run(|| drop(response));
            }

            self.exchange
                .output
                .wake_writers(self.exchange.transport, &mut teardown);
            self.input.fragments.clear_data();
            teardown.run(|| self.remove_fragment_mark());
            teardown.run(|| {
                self.transport.enqueue(Work::Close(token).into_token());
            });
            teardown.run(|| self.transport.resume_dispatch());
            teardown.finish();

            return;
        }

        (self.callbacks.apply_control)(control, connection, core);
    }
}
