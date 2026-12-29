use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use duplex_client_driver_worker::ClientWorker;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_transport::{Transport, TransportOptions};
use duplex_transport_worker::{BootstrapPortTable, ClaimError, PostMessageDriver};
use wasm_bindgen::JsValue;

use super::{Port, WorkerGlobal};

type Transports = (
    Transport<PostMessageDriver<ClientWorker>>,
    Transport<PostMessageDriver<ProviderWorker>>,
    Transport<PostMessageDriver<ClientWorker>>,
);

pub struct BootstrapFixture;

impl BootstrapFixture {
    pub const CHANNELS: [u32; 2] = [42, 7];

    pub fn create_ports() -> [Port; 3] {
        WorkerGlobal::install();

        std::array::from_fn(|_| Port::create("", &JsValue::UNDEFINED, ""))
    }

    pub fn claim_all(ports: &mut BootstrapPortTable) -> Result<Transports, ClaimError> {
        Ok((
            ports.claim_main(ClientWorker, TransportOptions::default())?,
            ports.claim_channel(42, ProviderWorker, TransportOptions::default())?,
            ports.claim_channel(7, ClientWorker, TransportOptions::default())?,
        ))
    }

    pub fn poll_ready<T>(future: Pin<&mut impl Future<Output = T>>) -> Option<T> {
        match future.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        }
    }
}
