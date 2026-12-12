use std::cell::RefCell;
use std::future::Future;
use std::panic;
use std::rc::Rc;

use duplex_core::{
    Channel, ChannelOptions, ErrorCode, Peer, Protocol, ProtocolCodec, Transport, WeakTransport,
};
use typecast_binary::Binary;
use wasm_bindgen::JsCast;

use super::accept::Accept;
use super::listener::WorkerListener;
use crate::driver::{MessageTarget, PostMessageDriver};

thread_local! {
    static TRANSPORTS: RefCell<Vec<WeakTransport<PostMessageDriver>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub struct WorkerScope {
    transport: Transport<PostMessageDriver>,
    relays: Rc<[(u32, Transport<PostMessageDriver>)]>,
}

impl WorkerScope {
    /// Call during module initialization to install the listener before the first host message arrives.
    pub fn accept() -> impl Future<Output = Self> {
        Accept::listen(js_sys::global().unchecked_into::<MessageTarget>())
    }

    #[must_use]
    pub fn listen() -> WorkerListener {
        WorkerListener::listen(js_sys::global().unchecked_into::<MessageTarget>())
    }

    pub(super) fn new(
        transport: Transport<PostMessageDriver>,
        relays: Rc<[(u32, Transport<PostMessageDriver>)]>,
    ) -> Self {
        TRANSPORTS.with(|transports| {
            let mut transports = transports.borrow_mut();

            transports.push(transport.downgrade());
            transports.extend(relays.iter().map(|(_, relay)| relay.downgrade()));
        });

        Self { transport, relays }
    }

    #[must_use]
    pub fn transport(&self) -> &Transport<PostMessageDriver> {
        &self.transport
    }

    #[must_use]
    pub fn find_port_transport<P: Protocol>(&self) -> Option<&Transport<PostMessageDriver>> {
        self.relays
            .iter()
            .find(|(channel, _)| *channel == P::CHANNEL_ID)
            .map(|(_, relay)| relay)
    }

    #[must_use]
    pub fn transport_for<P: Protocol>(&self) -> &Transport<PostMessageDriver> {
        self.relays
            .iter()
            .find(|(channel, _)| *channel == P::CHANNEL_ID)
            .map_or(&self.transport, |(_, relay)| relay)
    }

    #[must_use]
    pub fn create_channel<P: Peer<OpenPayload = ()>>(&self) -> Channel<P, PostMessageDriver>
    where
        P::Protocol: ProtocolCodec<Binary>,
    {
        self.create_channel_with_options(ChannelOptions::default())
    }

    #[must_use]
    pub fn create_channel_with_options<P: Peer<OpenPayload = ()>>(
        &self,
        options: ChannelOptions,
    ) -> Channel<P, PostMessageDriver>
    where
        P::Protocol: ProtocolCodec<Binary>,
    {
        Channel::new(self.transport_for::<P::Protocol>(), options)
    }

    pub fn report_panics() {
        let previous_hook = panic::take_hook();

        panic::set_hook(Box::new(move |info| {
            previous_hook(info);
            web_sys::console::error_1(&info.to_string().into());

            let _ = TRANSPORTS.try_with(|transports| {
                let Ok(transports) = transports.try_borrow() else {
                    return;
                };

                for transport in transports.iter().filter_map(WeakTransport::upgrade) {
                    transport.close_all(ErrorCode::Panic);
                }
            });
        }));
    }
}
