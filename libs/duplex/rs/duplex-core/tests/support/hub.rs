use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{Bundle, Channel, ChannelOptions};
use duplex_test_support::fixtures::calculator_provider::{Add, Calculator, Log};
use duplex_test_support::{Memory, create_recorder};

pub fn create_keyed_options(key: u32) -> ChannelOptions {
    ChannelOptions {
        bundle: Bundle::Key(key),
        ..ChannelOptions::default()
    }
}

pub fn create_message_recorder(
    calculator: &Channel<Calculator, Memory>,
) -> Rc<RefCell<Vec<String>>> {
    let (records, record) = create_recorder();

    calculator.subscribe::<Log>({
        let record = record.clone();

        move |log, _next| record(log.text.to_string())
    });
    calculator.handle(move |add: Add, response, _next| {
        record(format!("{}+{}", add.a, add.b));
        response.respond(add.a + add.b);
    });

    records
}
