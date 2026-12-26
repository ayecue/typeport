use duplex_transport::Bundle;

use crate::codec::PendingBody;

pub(crate) struct QueuedMessage {
    pub(crate) body: PendingBody,
    pub(crate) bundle: Bundle,
}
