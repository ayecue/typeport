use std::rc::Rc;

use duplex_core::definition::Version;

use crate::endpoint::SessionCodec;

#[derive(Clone)]
pub(crate) struct Session {
    pub(crate) core: Version,
    pub(crate) protocol: Version,
    pub(crate) codec: Option<Rc<dyn SessionCodec>>,
}

impl Session {
    pub(in crate::channel) fn is_native(&self) -> bool {
        self.codec.is_none()
    }

    pub(in crate::channel) fn send_session(
        &self,
        connection: duplex_core::ConnectionId,
        generation: u64,
    ) -> duplex_strategy::SendSession {
        duplex_strategy::SendSession {
            connection: connection.value(),
            generation,
            major: self.protocol.major,
            minor: self.protocol.minor,
            native: self.is_native(),
        }
    }

    pub(crate) fn minor(&self) -> u16 {
        self.protocol.minor
    }

    pub(crate) fn packs_items(&self) -> bool {
        self.core.major >= 2 || self.core.minor >= 1
    }

    pub(crate) fn has_codec(&self) -> bool {
        self.codec.is_some()
    }
}
