use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use duplex_core::{Channel, ChannelOptions, Error, Requirement, Violation};
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{
    Calculator, Divide, Phase, Progress, Quotient, Step, Sum,
};
use duplex_test_support::{Memory, MemoryQueue};

pub fn create_unvalidated_options() -> ChannelOptions {
    ChannelOptions {
        skip_validation: true,
        ..ChannelOptions::default()
    }
}

pub fn create_validation_error(path: &[u32], requirement: Requirement) -> Error {
    Error::Invalid(Violation {
        path: path.to_vec(),
        requirement,
    })
}

pub fn create_connected_pair(
    user: ChannelOptions,
    calculator: ChannelOptions,
) -> (
    Channel<User, Memory>,
    Channel<Calculator, Memory>,
    MemoryQueue,
) {
    let (user, calculator, queue) = Memory::create_pair_between(user, calculator);

    queue.deliver();

    (user, calculator, queue)
}

pub fn create_divide_counter(calculator: &Channel<Calculator, Memory>) -> Rc<RefCell<u32>> {
    let handler_count = Rc::new(RefCell::new(0));

    calculator.handle({
        let handler_count = Rc::clone(&handler_count);

        move |divide: Divide, responder, _next| {
            *handler_count.borrow_mut() += 1;
            responder.respond(Quotient::Exact {
                value: divide.dividend / divide.divisor,
            });
        }
    });

    handler_count
}

pub fn create_divide(precision: u8) -> calculator_client::Divide {
    calculator_client::Divide {
        dividend: 6,
        divisor: 3,
        precision: Some(precision),
    }
}

pub fn create_step(name: &str) -> Step {
    Step {
        name: name.to_owned(),
        result: None,
        duration: None,
    }
}

pub fn create_progress(steps: Vec<Step>) -> Progress<'static> {
    Progress {
        phase: Phase::Active,
        done_share: None,
        steps: steps.into(),
        counts: BTreeMap::default(),
        note: None,
        eta: None,
    }
}

pub type ExchangeStore = Rc<RefCell<Vec<Box<dyn std::any::Any>>>>;

pub fn store_sum_exchanges(calculator: &Channel<Calculator, Memory>) -> ExchangeStore {
    let exchange_store: ExchangeStore = Rc::default();

    calculator.handle({
        let exchange_store = Rc::clone(&exchange_store);

        move |_: Sum, exchange, _next| exchange_store.borrow_mut().push(Box::new(exchange))
    });

    exchange_store
}
