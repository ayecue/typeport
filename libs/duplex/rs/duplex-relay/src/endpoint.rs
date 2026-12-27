use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{ConnectionId, ErrorCode};
use duplex_local_messaging::PortError;
use duplex_local_messaging::relay::{InputControl, RelaySender};
use duplex_transport::endpoint::{Endpoint, Inbound, Teardown};
use duplex_transport::{Driver, Error};
use typecast_binary::BinaryWriter;

use super::forwarder::RelayForwarder;
use super::link::RelayLink;

pub(crate) struct RelayEndpoint<D: Driver> {
    port_sender: RefCell<Option<Rc<RelaySender>>>,
    port_input: InputControl,
    batch: RefCell<BinaryWriter>,
    pub(super) link: Rc<RelayLink<D>>,
}

impl<D: Driver> RelayEndpoint<D> {
    pub(crate) fn new(
        port_sender: RelaySender,
        port_input: InputControl,
        link: Rc<RelayLink<D>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            port_sender: RefCell::new(Some(Rc::new(port_sender))),
            port_input,
            batch: RefCell::default(),
            link,
        })
    }

    fn close_port(&self, connection: Option<ConnectionId>, reason: ErrorCode) {
        let mut teardown = Teardown::default();

        self.link.close().finish_close();
        teardown.run(|| self.port_input.close_receiver());
        teardown.run(|| self.link.resume_reads());
        teardown.run(|| self.send_close(connection, reason));
        teardown.finish();
    }

    fn send_close(&self, connection: Option<ConnectionId>, reason: ErrorCode) {
        let Some(port_sender) = self.port_sender.borrow_mut().take() else {
            return;
        };
        let Some(connection) = self.link.close().take_pending_close().or(connection) else {
            return;
        };
        let batch = self.link.forwarder().encode_close_batch(
            &mut self.batch.borrow_mut(),
            connection,
            reason,
        );

        if let Some(close_batch) = batch {
            port_sender.close(close_batch);
        }
    }

    fn advance_close(&self, reason: ErrorCode) {
        if let Some(transport) = self.link.transport() {
            if self.port_input.has_pending() || self.link.close().has_pending_close() {
                return;
            }

            if self.link.close().connection().is_some() {
                let Some(permit) = transport.reserve_write() else {
                    transport.request_capacity();

                    return;
                };

                if let Some(connection) = self.link.close().begin_remote_close() {
                    self.link
                        .forwarder()
                        .close_remote(permit, connection, reason);
                    transport.flush_all();

                    return;
                }
            }
        }

        self.close_port(self.link.close().take_connection(), reason);
    }
}

impl<D: Driver> Drop for RelayEndpoint<D> {
    fn drop(&mut self) {
        // Wake blocked senders even if the relay task is never polled again.
        self.port_input.close_receiver();
    }
}

impl<D: Driver> Endpoint for RelayEndpoint<D> {
    fn start(&self) {
        // Capacity requests are ignored during preparation and security negotiation.
        if self.needs_capacity() {
            self.resume_writes();
        }
    }

    fn complete_write(&self) {
        if let Some(connection) = self.link.close().take_pending_close() {
            self.close_port(
                Some(connection),
                self.link
                    .close()
                    .close_reason()
                    .unwrap_or(ErrorCode::ConnectionLoss),
            );
        } else {
            self.port_input.acknowledge();
        }
    }

    fn has_pending_output(&self) -> bool {
        !self.link.close().is_closed()
            && (self.port_input.has_pending()
                || self.port_input.is_closed()
                || self.link.close().close_reason().is_some())
    }

    fn batch_size(&self) -> usize {
        self.link.forwarder().pending_bytes()
    }

    fn needs_capacity(&self) -> bool {
        !self.link.close().is_closed()
            && (self.link.forwarder().has_pending()
                || (self.link.close().close_reason().is_some()
                    && !self.port_input.has_pending()
                    && !self.link.close().has_pending_close()))
    }

    fn resume_writes(&self) {
        let Some(transport) = self.link.transport() else {
            return;
        };

        if self.link.close().is_closed() || transport.reason().is_some() {
            return;
        }

        let mut teardown = Teardown::default();

        if let Some(batch) = self.link.forwarder().take_batch() {
            let mut result = Ok(true);

            teardown.run(|| {
                result = self
                    .link
                    .forwarder()
                    .forward_batch(&transport, self.link.close(), &batch);
            });
            if matches!(result, Ok(false)) {
                if !self.link.close().is_closed() {
                    self.link.forwarder().store_batch(batch);
                    transport.request_capacity();
                }

                return;
            }

            if let Err(error) = result {
                teardown.run(|| self.port_input.close_receiver());
                teardown.run(|| {
                    self.close(match error {
                        Error::Rejection(reason) | Error::ChannelEnd(reason) => reason,
                        _ => ErrorCode::MalformedMessage,
                    });
                });
                teardown.finish();

                return;
            }

            if self.link.close().is_closed() || transport.reason().is_some() {
                teardown.finish();

                return;
            }
        }

        if let Some(reason) = self.link.close().close_reason() {
            teardown.run(|| self.close(reason));
        }

        teardown.finish();
    }

    fn receive(self: Rc<Self>, inbound: Inbound<'_>) {
        self.receive_slices(&[inbound]);
    }

    fn requires_grouped_slices(&self) -> bool {
        true
    }

    fn receive_slices(self: Rc<Self>, slices: &[Inbound<'_>]) {
        if self.link.close().is_closed() || self.link.close().close_reason().is_some() {
            return;
        }

        let port_batch = {
            let mut batch = self.batch.borrow_mut();

            self.link
                .forwarder()
                .encode_inbound_slices(&mut batch, slices)
        };
        let Some(bytes) = port_batch else {
            return;
        };

        let mut teardown = Teardown::default();
        // The port has already accepted the batch when its receiver's waker panics.
        let mut result = Ok(());

        // Track only accepted Ack and Close frames, before waking a receiver that can reenter.
        teardown.run(|| {
            let sender = self.port_sender.borrow().clone();
            let Some(sender) = sender else {
                return;
            };

            result = sender.try_send(bytes, || {
                RelayForwarder::track_inbound(self.link.close(), slices);
            });
        });
        teardown.run(|| match result {
            Ok(()) if !self.link.close().is_closed() => self.link.pause_reads(),
            Ok(()) => {}
            Err(PortError::Rejection(reason)) => self.close(reason),
            Err(_) => self.close(ErrorCode::ConnectionLoss),
        });
        teardown.finish();
    }

    fn handle_disconnect(&self, reason: ErrorCode) {
        self.close_port(self.link.close().take_connection(), reason);
    }

    fn close(&self, reason: ErrorCode) {
        if self.link.close().is_closed() {
            return;
        }

        let mut teardown = Teardown::default();

        if let Some(transport) = self.link.transport() {
            if let Some(reason) = transport.reason() {
                self.handle_disconnect(reason);

                return;
            }

            if self.link.close().begin_close(reason) {
                teardown.run(|| self.port_input.seal());
            }
        }

        teardown.run(|| self.advance_close(reason));
        teardown.finish();
    }
}
