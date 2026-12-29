use duplex_channel::{NextMessage, StreamResponder};
use tokio::task;

use super::protocol::work_client::{ParentRouter, Wait};

pub struct Waiter;

impl ParentRouter for Waiter {
    fn handle_wait(
        &self,
        message: Wait,
        responder: StreamResponder<(), u32, u32>,
        _next: NextMessage<Wait>,
    ) {
        task::spawn_local(async move {
            let mut items = responder.start_items();

            for number in 1..=message.count {
                if items.send(number).await.is_err() {
                    return;
                }
            }

            items.end((1..=message.count).sum());
        });
    }
}
