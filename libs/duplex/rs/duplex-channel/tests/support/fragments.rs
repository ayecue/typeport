use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::{Channel, ChannelOptions, Responder};
use duplex_client::ClientChannel;
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Add, Calculator};
use duplex_test_support::{Memory, MemoryQueue};

pub const LONG_LOG_LENGTH: usize = 300_000;

pub struct CrossedChannelContainer {
    pub user: ClientChannel<User, Memory>,
    pub log_calculator: ProviderChannel<Calculator, Memory>,
    pub log_user: ClientChannel<User, Memory>,
    pub calculator: ProviderChannel<Calculator, Memory>,
    pub queue: MemoryQueue,
}

impl CrossedChannelContainer {
    pub fn create(options: ChannelOptions) -> Self {
        let (near, far, queue) = Memory::create_transports();
        let channels = Self {
            user: duplex_client::Client::new(&near, options.clone())
                .connect()
                .unwrap(),
            log_calculator: duplex_provider::Provider::new(&near, options.clone())
                .listen()
                .unwrap(),
            log_user: duplex_client::Client::new(&far, options.clone())
                .connect()
                .unwrap(),
            calculator: duplex_provider::Provider::new(&far, options)
                .listen()
                .unwrap(),
            queue,
        };

        channels.queue.deliver();
        assert!(channels.user.connection().is_some());
        assert!(channels.log_user.connection().is_some());

        channels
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
}
