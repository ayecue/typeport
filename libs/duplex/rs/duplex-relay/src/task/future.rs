use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use duplex_core::ErrorCode;
use duplex_local_messaging::relay::{OutputStatus, RelayReceiver};
use duplex_transport::Driver;
use duplex_transport::endpoint::Teardown;

use crate::link::RelayLink;

#[must_use = "poll the relay to forward port batches"]
pub struct Relay<D: Driver> {
    pub(super) link: Rc<RelayLink<D>>,
    pub(super) receiver: RelayReceiver,
    pub(super) port_output: OutputStatus,
}

impl<D: Driver> Future for Relay<D> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        let relay = self.get_mut();

        loop {
            let Some(transport) = relay.link.transport() else {
                return Poll::Ready(());
            };

            if relay.port_output.poll_available(context).is_ready() {
                relay.link.resume_reads();
            }

            if relay.link.close().is_closed() {
                transport.detach();

                return Poll::Ready(());
            }

            let Poll::Ready(batch) = relay.receiver.poll_receive(context) else {
                return Poll::Pending;
            };
            let Some(endpoint) = transport.endpoint() else {
                return Poll::Ready(());
            };

            relay.receiver.register(context);

            if let Some(batch) = batch {
                relay.link.forwarder().store_batch(batch);
                endpoint.resume_writes();
            } else {
                endpoint.close(
                    relay
                        .link
                        .close()
                        .close_reason()
                        .unwrap_or(ErrorCode::ConnectionLoss),
                );
                if !relay.link.close().is_closed() {
                    return Poll::Pending;
                }
            }
        }
    }
}

impl<D: Driver> Drop for Relay<D> {
    fn drop(&mut self) {
        let mut teardown = Teardown::default();

        self.link.close().finish_close();
        teardown.run(|| self.link.resume_reads());
        if let Some(transport) = self.link.transport() {
            teardown.run(|| transport.detach());
        }

        teardown.finish();
    }
}
