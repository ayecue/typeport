use super::Message;
use crate::protocol::NoResponse;

pub trait NotificationMessage: Message<Exchange = NoResponse> {
    type Ref<'a>;
}
