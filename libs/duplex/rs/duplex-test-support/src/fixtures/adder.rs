use duplex_channel::{NextMessage, Responder};

use super::calculator_provider::{Add, CalculatorRouter};

pub struct Adder;

impl CalculatorRouter for Adder {
    fn handle_add(&self, request: Add, response: Responder<i64>, _next: NextMessage<Add>) {
        response.respond(request.a + request.b);
    }
}
