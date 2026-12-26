use super::state::{InboundState, OutboundState, QueuedMessage};

pub(crate) enum Flow {
    Inbound(InboundState),
    Outbound(OutboundState),
    Notification(QueuedMessage),
}
