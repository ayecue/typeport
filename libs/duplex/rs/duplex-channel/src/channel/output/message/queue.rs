use duplex_core::{ConnectionId, MessageRequirementTable, Peer, Protocol};
use duplex_strategy::Urgency;
use duplex_transport::Driver;

use crate::channel::context::ExchangeContext;
use crate::channel::output::FlushOutcome;
use crate::channel::session::{MessageWrite, MessageWriteBody, Session};
use crate::keys::EntryId;

pub(in crate::channel) struct PendingSender<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
}

impl<'a, P: Peer, D: Driver> PendingSender<'a, P, D> {
    const NEWEST_MINOR: u16 = <P::Protocol as Protocol>::VERSION.minor;

    pub(in crate::channel) fn new(exchange: ExchangeContext<'a, P, D>) -> Self {
        Self { exchange }
    }

    pub(super) fn finish_dispatch(&self, id: EntryId) {
        if self.exchange.store.finish_dispatch(id) {
            self.exchange.start_input(id);
        }
    }

    pub(in crate::channel) fn flush_queue(
        &self,
        connection: ConnectionId,
        generation: u64,
        session: &Session,
    ) -> FlushOutcome {
        let Some(transport) = self.exchange.transport.upgrade() else {
            return FlushOutcome::SessionEnd;
        };

        while self.exchange.store.queue_len() > 0 {
            if !self.exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }

            match self
                .exchange
                .output
                .flush_deferred_frames(&self.exchange, Some(generation))
            {
                FlushOutcome::Complete => {}
                FlushOutcome::WaitForCapacity => {
                    self.exchange.output.request_capacity(&transport);

                    return FlushOutcome::WaitForCapacity;
                }
                FlushOutcome::SessionEnd => return FlushOutcome::SessionEnd,
            }

            if !self.exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }

            let permit = transport.reserve_next();

            if !self.exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }

            let Some(permit) = permit else {
                self.exchange.output.request_capacity(&transport);

                return FlushOutcome::WaitForCapacity;
            };

            let Some((id, type_id, exchange_id, message)) = self.exchange.store.dequeue_message()
            else {
                break;
            };
            let requirements = P::SEND_REQUIREMENTS
                .get(type_id as usize)
                .copied()
                .unwrap_or(&MessageRequirementTable::NONE);
            let result = self
                .exchange
                .describe_send(
                    Some(session.send_session(connection, generation)),
                    type_id,
                    message.body.since,
                    requirements,
                    Some(message.bundle),
                    Urgency::Ordinary,
                )
                .and_then(|description| {
                    let output = MessageWrite::bind::<P>(session, description, message.body.since)?;
                    let body = MessageWriteBody::PendingBody(&message.body, Self::NEWEST_MINOR);

                    permit.write(
                        output.frame_settings(connection),
                        |frames| {
                            output.write(frames, exchange_id, body)?;

                            self.exchange.verify_generation(generation)
                        },
                        || {
                            if exchange_id.is_some() {
                                self.finish_dispatch(id);
                            }
                        },
                    )?;
                    if description.urgency == Urgency::Prompt && self.exchange.is_live(generation) {
                        transport.request_prompt_flush();
                    }

                    Ok(())
                });

            if let Err(error) = result
                && exchange_id.is_some()
            {
                self.exchange.store.fail_dequeued_outbound(id, &error);
            }

            if !self.exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }
        }

        if self.exchange.is_live(generation) {
            FlushOutcome::Complete
        } else {
            FlushOutcome::SessionEnd
        }
    }
}
