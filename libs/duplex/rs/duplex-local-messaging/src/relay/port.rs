use super::{RelayReceiver, RelaySender};
use crate::slot::PortSlot;
use crate::{Port, PortReceiver, PortSender};

pub struct RelayPort {
    pub sender: RelaySender,
    pub receiver: RelayReceiver,
}

impl RelayPort {
    #[must_use]
    pub fn create_pair() -> (Self, Port) {
        let input = PortSlot::default();
        let output = PortSlot::default();
        let task = Port {
            sender: PortSender::new(input.clone()),
            receiver: PortReceiver::new(output.clone()),
        };
        let relay = Self {
            sender: RelaySender(output),
            receiver: RelayReceiver(input),
        };

        (relay, task)
    }
}
