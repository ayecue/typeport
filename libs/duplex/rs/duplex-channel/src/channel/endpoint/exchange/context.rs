use std::rc::Weak;
use std::time::Duration;

use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_transport::{Driver, Error};

use crate::channel::context::ExchangeContext;
use crate::channel::endpoint::ChannelEndpoint;
use crate::channel::output::{
    RejectionSender, RequestCancellation, RequestItemWriter, RequestSender, ResponseItemWriter,
    ResponseSender,
};
use crate::channel::session::Session;
use crate::exchange::ExchangeIo;
use crate::keys::EntryId;

impl<P: Peer, D: Driver> ChannelEndpoint<P, D> {
    pub(in crate::channel::endpoint) fn exchange(&self) -> ExchangeContext<'_, P, D> {
        ExchangeContext {
            store: &self.store,
            controls: &self.input.controls,
            output: &self.output,
            settings: &self.settings,
            lifecycle: &self.lifecycle,
            transport: &self.transport,
            peer: std::marker::PhantomData,
        }
    }

    pub(in crate::channel::endpoint) fn exchange_channel(&self) -> Weak<dyn ExchangeIo> {
        Weak::clone(&self.this) as Weak<dyn ExchangeIo>
    }

    pub(super) fn active_target(&self) -> Result<Option<(ConnectionId, Session)>, Error> {
        if let Some(reason) = self.input.controls.remote_close() {
            return Err(Error::ChannelEnd(reason));
        }

        self.lifecycle.active_session()
    }

    pub(super) fn active_route(&self) -> Result<Option<(ConnectionId, u64, Session)>, Error> {
        if let Some(reason) = self.input.controls.remote_close() {
            return Err(Error::ChannelEnd(reason));
        }

        self.lifecycle.active_route()
    }

    pub(in crate::channel::endpoint) fn schedule_deadline(&self, at: Duration) {
        let this = Weak::clone(&self.this);

        self.deadlines.schedule(&self.transport, at, move || {
            if let Some(channel) = this.upgrade() {
                channel.handle_deadline();
            }
        });
    }

    fn handle_deadline(&self) {
        self.deadlines.handle_due::<P>(
            &self.transport,
            &self.settings,
            &self.store,
            |id| self.reject_inbound(id, ErrorCode::Timeout),
            |next| self.schedule_deadline(next),
        );
    }

    pub(super) fn cancel_outbound(&self, id: EntryId, code: ErrorCode) {
        RequestCancellation::new(self.exchange()).cancel_outbound(id, code);
    }

    pub(in crate::channel::endpoint) fn reject_inbound(
        &self,
        id: EntryId,
        rejection: impl Into<duplex_transport::frame::Rejection>,
    ) {
        let on_overload = |code| self.close(code);

        RejectionSender::new(self.exchange(), &on_overload).reject_inbound(id, rejection);
    }

    pub(super) fn request_sender(&self) -> RequestSender<'_, P, D> {
        RequestSender::new(self.exchange())
    }

    pub(super) fn request_items(&self) -> RequestItemWriter<'_, P, D> {
        RequestItemWriter::new(self.exchange())
    }

    pub(super) fn response_sender<'a>(
        &'a self,
        on_overload: &'a dyn Fn(ErrorCode),
    ) -> ResponseSender<'a, P, D> {
        ResponseSender::new(self.exchange(), on_overload)
    }

    pub(super) fn response_items<'a>(
        &'a self,
        on_overload: &'a dyn Fn(ErrorCode),
    ) -> ResponseItemWriter<'a, P, D> {
        ResponseItemWriter::new(self.exchange(), on_overload)
    }
}
