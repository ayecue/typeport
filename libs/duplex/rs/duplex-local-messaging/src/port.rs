use crate::slot::PortSlot;
use crate::{PortReceiver, PortSender};

pub struct Port {
    pub(crate) sender: PortSender,
    pub(crate) receiver: PortReceiver,
}

impl Port {
    #[must_use]
    pub fn create_pair() -> (Self, Self) {
        let to_task = PortSlot::default();
        let to_relay = PortSlot::default();

        (
            Self {
                sender: PortSender::new(to_task.clone()),
                receiver: PortReceiver::new(to_relay.clone()),
            },
            Self {
                sender: PortSender::new(to_relay),
                receiver: PortReceiver::new(to_task),
            },
        )
    }

    #[must_use]
    pub fn split(self) -> (PortSender, PortReceiver) {
        (self.sender, self.receiver)
    }
}
