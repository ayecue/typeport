use std::rc::Weak;

use crate::exchange::io::ExchangeIo;
use crate::keys::EntryId;

pub struct OutgoingExchange {
    pub(crate) channel: Weak<dyn ExchangeIo>,
    pub(crate) message: EntryId,
}
