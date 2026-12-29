use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use duplex_transport::{PreparedTransport, Transport};
use duplex_transport_http::{DownstreamMode, TransportId};
use hyper::StatusCode;
use typecast_stream::BufferPool;

use super::HttpOptions;
use super::cors::Cors;
use crate::driver::HttpDriver;
use crate::session::{Scope, Session};

const SWEEP_INTERVAL: Duration = Duration::from_secs(1);

pub(super) struct Entry {
    pub(super) client: Rc<Session>,
    // The session has only a weak reference back to its transport and application handles.
    _scope: Rc<Scope>,
}

type Configure<M> = dyn Fn(&Transport<HttpDriver<M>>) -> Result<Box<dyn std::any::Any>, StatusCode>;
type Prepare<M> = dyn Fn(HttpDriver<M>) -> PreparedTransport<HttpDriver<M>>;

pub(crate) struct Server<M: DownstreamMode> {
    pub(crate) options: HttpOptions,
    pub(super) prepare: Box<Prepare<M>>,
    pub(crate) cors: Cors,
    pub(crate) buffers: RefCell<BufferPool>,
    pub(super) clients: RefCell<HashMap<TransportId, Entry>>,
    pub(super) configure: Box<Configure<M>>,
    pub(super) closed: std::cell::Cell<bool>,
}

impl<M: DownstreamMode> Server<M> {
    pub(super) async fn sweep(self: Rc<Self>) {
        let mut ticks = tokio::time::interval(SWEEP_INTERVAL);
        let mut clients_to_disconnect = Vec::new();

        loop {
            ticks.tick().await;

            let idle_timeout = self.options.idle_timeout;

            clients_to_disconnect.extend(
                self.clients
                    .borrow_mut()
                    .extract_if(|_, entry| {
                        entry.client.should_disconnect(SWEEP_INTERVAL, idle_timeout)
                    })
                    .map(|(_, client)| client),
            );
            for entry in clients_to_disconnect.drain(..) {
                entry.client.disconnect();
            }
        }
    }

    pub(crate) fn find(&self, id: TransportId) -> Option<Rc<Session>> {
        let client = Rc::clone(&self.clients.borrow().get(&id)?.client);

        client.note_request();

        Some(client)
    }

    pub(crate) fn open(&self) -> Result<(TransportId, Rc<Session>), StatusCode> {
        if self.closed.get() || self.clients.borrow().len() >= self.options.max_transports {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }

        let id = loop {
            let id = TransportId::create_random().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;

            if !self.clients.borrow().contains_key(&id) {
                break id;
            }
        };
        let client = Rc::new(Session::new(self.options.max_backlog));
        let owner = (self.prepare)(HttpDriver::<M>::new(Rc::clone(&client)));
        let handles = (self.configure)(owner.transport())?;

        if self.closed.get() {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }

        let transport = owner.start().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

        if self.closed.get() {
            client.disconnect();

            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }

        let scope = Rc::new(Scope::new(Some(Box::new((transport, handles)))));

        client.scope.set(Rc::downgrade(&scope));
        self.clients.borrow_mut().insert(
            id,
            Entry {
                client: Rc::clone(&client),
                _scope: scope,
            },
        );

        Ok((id, client))
    }
}
