use std::task::{Context, Poll, ready};

use duplex_core::definition::ErrorCode;
use duplex_core::{Message, Peer};
use duplex_strategy::{BatchPolicy, SendSession};
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::frame::MessageSegment;
use duplex_transport::{Driver, Error};
use typecast_core::Codec;

use crate::binding::{Exchange, OutboundMessage};
use crate::channel::dispatch::DeadlineTimer;
use crate::channel::endpoint::ChannelEndpoint;
use crate::channel::options::SendOptions;
use crate::channel::output::{DeliveryBinding, MessageSender};
use crate::codec::Payload;
use crate::exchange::{ExchangeOutput, ItemSource, OutputHandle};
use crate::keys::EntryId;

type HandleOf<M> = <<M as Message>::Exchange as Exchange>::Handle;

impl<P: Peer, D: Driver> ChannelEndpoint<P, D> {
    pub(in crate::channel) fn install_batch_policy(&self, policy: BatchPolicy) {
        self.output.install_batch_policy(policy);
    }

    pub(in crate::channel) fn send_session(&self) -> Result<SendSession, Error> {
        let (connection, generation, session) = self.active_route()?.ok_or(Error::Unavailable)?;

        Ok(session.send_session(connection, generation))
    }

    pub(in crate::channel) fn send<C: Codec, M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        transport: &EndpointTransport<D>,
        body: &M,
        options: SendOptions,
    ) -> Result<HandleOf<M>, Error> {
        MessageSender::new(self.exchange()).send::<C, M>(
            transport,
            body,
            options,
            || self.active_route(),
            || self.exchange_channel(),
        )
    }

    pub(in crate::channel) fn delivery<'a>(
        &'a self,
        transport: &'a EndpointTransport<D>,
    ) -> DeliveryBinding<'a, P, D> {
        DeliveryBinding::new(
            transport,
            &self.settings,
            self.active_target(),
            self.current_connection(),
        )
    }

    pub(in crate::channel) fn send_prompt<C: Codec, M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        transport: &EndpointTransport<D>,
        body: &M,
    ) -> Result<HandleOf<M>, Error> {
        MessageSender::new(self.exchange())
            .with_prompt()
            .send::<C, M>(
                transport,
                body,
                SendOptions::default(),
                || self.active_route(),
                || self.exchange_channel(),
            )
    }
}

impl<P: Peer, D: Driver> ExchangeOutput for ChannelEndpoint<P, D> {
    fn poll_stream_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        if let Some((transport, generation)) = self.output.try_fast_item_transport(&self.exchange())
        {
            return self.request_sender().write_item_fast(
                id,
                value,
                context,
                self.active_target(),
                &transport,
                generation,
            );
        }

        ready!(self.poll_available(id, context))?;

        self.request_sender()
            .write_item(id, value, context, self.active_target())
    }

    fn poll_response_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        if let Some((transport, generation)) = self.output.try_fast_item_transport(&self.exchange())
        {
            let on_overload = |code| self.close(code);

            return self
                .response_sender(&on_overload)
                .write_item_fast(id, value, context, &transport, generation);
        }

        ready!(self.poll_available(id, context))?;

        let on_overload = |code| self.close(code);

        self.response_sender(&on_overload)
            .write_item(id, value, context)
    }

    fn poll_available(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        let credit = self
            .store
            .streams()
            .poll_output(id, context, OutputHandle::poll_available);

        if credit.is_pending() {
            self.store
                .deadlines()
                .pause_timeout(id, || DeadlineTimer::current_time(&self.transport));
        }

        ready!(credit)?;

        self.output
            .poll_write_capacity(&self.exchange(), id, context)
    }

    fn poll_open(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        ready!(
            self.store
                .streams()
                .poll_output(id, context, OutputHandle::poll_open)
        )?;

        self.output
            .poll_write_capacity(&self.exchange(), id, context)
    }

    fn cancel_write_wait(&self, id: EntryId) {
        if self.store.streams().cancel_credit_wait(id) {
            self.exchange()
                .resume_timeout(id, |at| self.schedule_deadline(at));
        }

        self.output.withdraw_write(&self.transport, id);
    }

    fn write_stream(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        let outcome = self
            .request_sender()
            .write_stream(id, segment, value, self.active_target());

        if let Err(error) = &outcome {
            self.record_error(error);
        }

        outcome
    }

    fn write_items(&self, id: EntryId, items: &mut dyn ItemSource) -> Result<(), Error> {
        let outcome = match self.store.handles().is_outbound(id) {
            Some(true) => self
                .request_items()
                .write_items(id, items, self.active_target()),
            Some(false) => {
                let on_overload = |code| self.close(code);

                self.response_items(&on_overload).write_items(id, items)
            }
            _ => Err(Error::ChannelEnd(ErrorCode::ClosedChannel)),
        };

        if let Err(error) = &outcome {
            self.record_error(error);
        }

        outcome
    }
}
