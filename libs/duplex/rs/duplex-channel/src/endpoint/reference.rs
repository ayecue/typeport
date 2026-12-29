use std::cell::OnceCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use duplex_core::Peer;
use duplex_transport::Driver;
use typecast_binary::Binary;
use typecast_core::Codec;

use crate::Channel;
use crate::channel::Attachment;

/// Identifies an attachment across restarts. It does not retain a session.
pub struct WeakChannel<P: Peer, D: Driver, C: Codec = Binary> {
    link: Rc<OnceCell<Weak<Attachment<P, D>>>>,
    codec: PhantomData<fn() -> C>,
}

impl<P: Peer, D: Driver, C: Codec> Clone for WeakChannel<P, D, C> {
    fn clone(&self) -> Self {
        Self {
            link: Rc::clone(&self.link),
            codec: PhantomData,
        }
    }
}

impl<P: Peer, D: Driver, C: Codec> WeakChannel<P, D, C> {
    pub(super) fn new() -> Self {
        Self {
            link: Rc::default(),
            codec: PhantomData,
        }
    }

    pub(super) fn bind(&self, attachment: &Rc<Attachment<P, D>>) {
        self.link
            .set(Rc::downgrade(attachment))
            .expect("the builder is consumed once");
    }

    pub fn upgrade(&self) -> Option<Channel<P, D, C>> {
        Some(Channel(self.link.get()?.upgrade()?, PhantomData))
    }
}
