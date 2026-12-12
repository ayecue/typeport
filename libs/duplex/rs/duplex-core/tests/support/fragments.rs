use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{Channel, ChannelOptions, Responder};
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Add, Calculator};
use duplex_test_support::{Memory, MemoryQueue};

pub const LONG_LOG_LENGTH: usize = 300_000;

pub struct CrossedChannelContainer {
    pub user: Channel<User, Memory>,
    pub log_calculator: Channel<Calculator, Memory>,
    pub log_user: Channel<User, Memory>,
    pub calculator: Channel<Calculator, Memory>,
    pub queue: MemoryQueue,
}

impl CrossedChannelContainer {
    pub fn create(options: ChannelOptions) -> Self {
        let (near, far, queue) = Memory::create_transports();
        let channels = Self {
            user: Channel::new(&near, options),
            log_calculator: Channel::new(&near, options),
            log_user: Channel::new(&far, options),
            calculator: Channel::new(&far, options),
            queue,
        };

        channels.queue.deliver();
        assert!(channels.user.connection().is_some());
        assert!(channels.log_user.connection().is_some());

        channels
    }
}

pub fn store_add_responders(
    calculator: &Channel<Calculator, Memory>,
) -> Rc<RefCell<Vec<Responder<i64>>>> {
    let responders = Rc::new(RefCell::new(Vec::new()));

    calculator.handle({
        let responders = Rc::clone(&responders);

        move |_: Add, response, _next| responders.borrow_mut().push(response)
    });

    responders
}
