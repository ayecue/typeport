use duplex_transport::Error;

use crate::codec::Body;

pub(crate) enum Event {
    Start(Body),
    Item(Body),
    End(Body),
    Failure(Body),
    Error(Error),
}

impl Event {
    pub(crate) fn ends(&self) -> bool {
        matches!(self, Self::End(_) | Self::Failure(_) | Self::Error(_))
    }
}
