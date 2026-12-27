use std::rc::Weak;

use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, ExchangeShape, Message, Peer};
use duplex_strategy::SendDescription;
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::{Driver, Error};
use typecast_core::Codec;

use super::sender::HandleOf;
use super::{MessageSender, PendingSender};
use crate::binding::{Exchange, MessagePayload, OutboundMessage};
use crate::channel::output::{FlushOutcome, FrameOutput};
use crate::channel::session::{MessageWrite, MessageWriteBody, Session};
use crate::exchange::{
    Entry, ExchangeIo, Flow, OutboundState, OutgoingExchange, QueuedMessage, ReceiveWindow,
    StreamPair,
};
use crate::keys::EntryId;

impl<'a, P: Peer, D: Driver> MessageSender<'a, P, D> {
    pub(super) fn write<C: Codec, M: OutboundMessage<C> + Message<Sender = P>>(
        &self,
        transport: &EndpointTransport<D>,
        body: &M,
        description: SendDescription,
        route: Option<(ConnectionId, u64, Session)>,
        resolve_exchange_channel: impl FnOnce() -> Weak<dyn ExchangeIo>,
    ) -> Result<HandleOf<M>, Error> {
        let pending_sender = PendingSender::new(self.exchange);

        let request = if let Some((connection, generation, session)) = route {
            let message = MessageWrite::bind::<P>(&session, description, M::SINCE)?;

            if self.exchange.store.queue_len() > 0 {
                match pending_sender.flush_queue(connection, generation, &session) {
                    FlushOutcome::Complete => {}
                    FlushOutcome::WaitForCapacity => {
                        return Err(Error::Rejection(ErrorCode::Overload));
                    }
                    FlushOutcome::SessionEnd => return Err(self.exchange.end_error()),
                }
            }

            match self
                .exchange
                .output
                .flush_deferred_frames(&self.exchange, Some(generation))
            {
                FlushOutcome::Complete => {}
                FlushOutcome::WaitForCapacity => {
                    return Err(Error::Rejection(ErrorCode::Overload));
                }
                FlushOutcome::SessionEnd => return Err(self.exchange.end_error()),
            }

            let waiting = transport.has_waiting_writers();

            self.exchange.verify_generation(generation)?;
            if waiting {
                return Err(Error::Rejection(ErrorCode::Overload));
            }

            let request = M::Exchange::HAS_RESPONSE
                .then(|| self.register_request::<M>(None))
                .transpose()?;
            let payload = MessagePayload::<M, C>::new(body);
            let result = FrameOutput::new(&self.exchange, transport).try_write_frame(
                message.frame_settings(connection),
                |frames| {
                    self.exchange.verify_generation(generation)?;

                    message.write(
                        frames,
                        request.map(|(_, exchange_id)| exchange_id),
                        MessageWriteBody::Value(&payload),
                    )
                },
                || self.exchange.verify_generation(generation),
                || {
                    if let Some((id, _)) = request {
                        pending_sender.finish_dispatch(id);
                    }
                },
            );

            if let Err(error) = result {
                if let Some((id, _)) = request {
                    self.exchange.store.retire_failed_outbound(id);
                }

                return Err(error);
            }

            request
        } else {
            if M::Exchange::HAS_RESPONSE
                && self.exchange.store.outbound_count()
                    >= self.exchange.settings.limits.pending_items
            {
                return Err(Error::Rejection(ErrorCode::Overload));
            }

            let message = self.encode_body::<C, M>(body, description)?;

            self.verify_preconnection()?;

            let request = if M::Exchange::HAS_RESPONSE {
                Some(self.register_request::<M>(Some(message))?)
            } else {
                self.exchange.store.enqueue_notification(M::ID, message);

                None
            };

            // The initial handshake can complete during encoding.
            if let Some((connection, generation, session)) =
                self.exchange.lifecycle.active_route()?
            {
                pending_sender.flush_queue(connection, generation, &session);
            }

            request
        };

        Ok(M::create_handle(request.map(|(id, _)| OutgoingExchange {
            channel: resolve_exchange_channel(),
            message: id,
        })))
    }

    fn register_request<M: Message>(
        &self,
        queued_message: Option<QueuedMessage>,
    ) -> Result<(EntryId, u32), Error>
    where
        M::Exchange: Exchange,
    {
        let enqueue = queued_message.is_some();
        let initial_state = match queued_message {
            Some(message) => OutboundState::Queue(message, None),
            None => OutboundState::Dispatch(None),
        };
        let input = M::Exchange::HAS_RESPONSE_STREAM.then(|| {
            ReceiveWindow::new(
                self.exchange.settings.window,
                M::REQUIREMENTS.response_item_size,
            )
        });
        let output = M::Exchange::HAS_MESSAGE_STREAM.then_some(0);
        let streams = StreamPair::create(M::ID, input, output);
        let entry = Entry::new(M::ID, Flow::Outbound(initial_state), streams)
            .with_refs(M::Exchange::SENT_REFS);

        self.exchange
            .store
            .insert_outbound(self.exchange.settings.limits.pending_items, entry, enqueue)
            .ok_or(Error::Rejection(ErrorCode::Overload))
    }
}
