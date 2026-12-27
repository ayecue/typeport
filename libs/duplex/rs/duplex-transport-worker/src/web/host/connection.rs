use duplex_transport::{DriverCapabilities, Transport};
use web_sys::{MessageChannel, MessagePort};

use super::HostError;
use super::subscription::ErrorSubscription;
use crate::web::message_port::{OwnedPort, TransportOwner};
use crate::{MessageTarget, PostMessageDriver, TransportSetup, WorkerFamily};

/// Dropping the host ends the transport. The worker continues running and can
/// accept another main port on the next connection.
pub struct WorkerHost<R: DriverCapabilities<TransportKind = WorkerFamily>, H> {
    owner: TransportOwner<R>,
    handles: H,
    _errors: ErrorSubscription,
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>, H> WorkerHost<R, H> {
    /// Registers the host's channels in `configure`, then transfers the main port and one
    /// port per channel ID. After an error before the transfer, `ports` are still the caller's.
    pub fn connect<E>(
        worker: &MessageTarget,
        ports: &[(u32, MessagePort)],
        attachment: R,
        setup: impl Into<TransportSetup>,
        configure: impl FnOnce(&Transport<PostMessageDriver<R>>) -> Result<H, E>,
    ) -> Result<Self, HostError<E>> {
        Self::validate(ports)?;

        let pair = MessageChannel::new().map_err(HostError::Channel)?;
        let remote = OwnedPort::new(pair.port2());
        let mut owner =
            TransportOwner::prepare(OwnedPort::new(pair.port1()), attachment, setup.into());
        let handles = configure(owner.transport()).map_err(HostError::Setup)?;
        let errors = ErrorSubscription::install(worker.clone(), owner.transport().downgrade())
            .map_err(HostError::Transfer)?;

        Self::transfer(worker, ports, remote.port()).map_err(HostError::Transfer)?;

        // The worker can fail during the transfer. The prepared transport has then ended.
        owner.start().map_err(HostError::Start)?;

        Ok(Self {
            owner,
            handles,
            _errors: errors,
        })
    }

    fn validate<E>(ports: &[(u32, MessagePort)]) -> Result<(), HostError<E>> {
        for (index, (channel, port)) in ports.iter().enumerate() {
            for (other_channel, other_port) in &ports[..index] {
                if other_channel == channel {
                    return Err(HostError::DuplicateChannel(*channel));
                }

                if other_port == port {
                    return Err(HostError::DuplicatePort(*channel));
                }
            }
        }

        Ok(())
    }

    fn transfer(
        worker: &MessageTarget,
        ports: &[(u32, MessagePort)],
        remote: &MessagePort,
    ) -> Result<(), wasm_bindgen::JsValue> {
        let channels: Vec<u32> = ports.iter().map(|(channel, _)| *channel).collect();
        let transfer = js_sys::Array::of1(remote);

        for (_, port) in ports {
            transfer.push(port);
        }

        worker
            .post_message_with_transfer(&js_sys::Uint32Array::from(channels.as_slice()), &transfer)
    }

    #[must_use]
    pub fn transport(&self) -> &Transport<PostMessageDriver<R>> {
        self.owner.transport()
    }

    /// The value returned by the setup callback.
    #[must_use]
    pub fn handles(&self) -> &H {
        &self.handles
    }
}
