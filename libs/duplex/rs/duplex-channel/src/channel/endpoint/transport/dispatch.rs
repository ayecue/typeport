use std::rc::Rc;

use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::Driver;
use duplex_transport::endpoint::{DispatchDecision, Endpoint, Inbound};
use duplex_transport::frame::{CORE_MAJOR, Control};

use crate::channel::dispatch::{NotificationDispatch, RequestDispatch, SettlementDispatch};
use crate::channel::endpoint::ChannelEndpoint;
use crate::channel::endpoint::transition::TransitionCall;
use crate::channel::input::{InputHandler, SliceInput};
use crate::keys::WorkToken;
use crate::keys::work::Work;

impl<P: Peer, D: Driver> Endpoint for ChannelEndpoint<P, D> {
    fn start(&self) {
        self.start();
    }

    fn is_routable(&self) -> bool {
        self.eligible
    }

    fn receive(self: Rc<Self>, inbound: Inbound<'_>) {
        let Some(transport) = self.transport.upgrade() else {
            return;
        };

        let callbacks = InputHandler {
            defer: &|input| self.policy.defer(input),
            apply_control: &|control, connection, core| {
                self.apply_control(control, connection, core);
            },
            record_activity: &|| self.record_activity(),
            close: &|code| self.close(code),
            schedule_deadline: &|at| self.schedule_deadline(at),
        };

        SliceInput::new(
            self.exchange(),
            &transport,
            &self.input,
            &self.handlers,
            callbacks,
        )
        .read_slice(inbound);
    }

    fn prepare_dispatch(&self, work: &WorkToken, reads_paused: bool) -> DispatchDecision {
        let Work::Message(id) = Work::from_token(*work) else {
            return DispatchDecision::Proceed;
        };

        if self.input.controls.is_closing() || !self.store.is_ready_unary(id) {
            return DispatchDecision::Proceed;
        }

        if reads_paused {
            DispatchDecision::Reject
        } else {
            DispatchDecision::Wait
        }
    }

    fn reject(&self, work: WorkToken) {
        let Work::Message(id) = Work::from_token(work) else {
            unreachable!();
        };

        self.store.release_input_slot();
        self.reject_inbound(id, ErrorCode::Overload);
    }

    fn has_pending_output(&self) -> bool {
        (!self.started.get() && self.close_reason().is_none())
            || self
                .output
                .has_pending_output(self.lifecycle.has_active(), self.store.queue_len())
    }

    fn needs_capacity(&self) -> bool {
        self.output
            .needs_capacity(self.lifecycle.has_active(), self.store.queue_len())
    }

    fn resume_writes(&self) {
        self.output.resume(self.exchange(), |open| {
            TransitionCall::resume(self, open);
        });
    }

    fn process(&self, work: WorkToken) {
        let work = Work::from_token(work);

        match work {
            Work::Message(id) => {
                if self.input.controls.is_closing() {
                    self.store.release_input_slot();
                } else {
                    let on_overload = |code| self.close(code);

                    RequestDispatch::new(
                        self.exchange(),
                        &self.handlers,
                        self.exchange_channel(),
                        &on_overload,
                    )
                    .handle_message(id);
                }
            }
            Work::Notification(id) => {
                NotificationDispatch::<P, D>::new(
                    &self.store,
                    &self.handlers,
                    &self.lifecycle,
                    self.settings.validation.input,
                )
                .handle_notification(id);
            }
            Work::Settlement(id) => {
                SettlementDispatch::new(self.exchange()).handle_settle(id);
            }
            Work::Close(token) => {
                if let Some(close) = self.input.controls.take_remote_close(token)
                    && self.lifecycle.is_generation(close.generation)
                {
                    self.apply_control(
                        Control::Close {
                            reason: close.reason,
                        },
                        Some(close.connection),
                        CORE_MAJOR,
                    );
                }
            }
        }
    }

    fn has_pending_close(&self) -> bool {
        self.input.controls.is_closing()
    }

    fn handle_disconnect(&self, reason: ErrorCode) {
        if self.output.controls().take_close().is_some() {
            self.detach_after_close();

            return;
        }

        self.handle_transport_end(reason);
    }

    fn close(&self, reason: ErrorCode) {
        Self::close(self, reason);
    }
}
