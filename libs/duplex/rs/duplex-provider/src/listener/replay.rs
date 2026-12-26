use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::endpoint::AckControl;
use duplex_core::ConnectionId;

struct Entry {
    open_id: u32,
    control: Rc<AckControl>,
}

/// The `Ack` for repeats of the accepted `Open`. It is stored before the commit, so an
/// entry only applies once its connection is the active one.
#[derive(Default)]
pub(super) struct ReplayStore(RefCell<Option<Entry>>);

impl ReplayStore {
    pub(super) fn store(&self, open_id: u32, control: &Rc<AckControl>) {
        self.0.replace(Some(Entry {
            open_id,
            control: Rc::clone(control),
        }));
    }

    pub(super) fn find(&self, open_id: u32, connection: ConnectionId) -> Option<Rc<AckControl>> {
        self.0
            .borrow()
            .as_ref()
            .filter(|entry| entry.open_id == open_id && entry.control.connection == connection)
            .map(|entry| Rc::clone(&entry.control))
    }

    pub(super) fn clear(&self) {
        self.0.take();
    }
}
