use duplex_channel::{NextMessage, Responder};

use super::protocol::work_provider::{self, WorkerRouter};

pub struct Echo;

impl WorkerRouter for Echo {
    fn handle_print(
        &self,
        message: work_provider::Print<'static>,
        responder: Responder<String>,
        _next: NextMessage<work_provider::Print<'static>>,
    ) {
        responder.respond(message.text.into_owned());
    }
}
