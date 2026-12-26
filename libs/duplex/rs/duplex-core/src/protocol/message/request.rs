use super::Message;

/// A request whose decoded fields can borrow from the incoming frame.
pub trait RequestMessage: Message {
    type Ref<'a>;
}
