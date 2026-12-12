use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{Channel, ChannelOptions, Error, IncomingStream, Responder};
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Count, Phase, Sum};
use duplex_test_support::fixtures::sum_terms;
use duplex_test_support::{Memory, MemoryQueue, TaskQueue, create_recorder};

pub const WINDOW: u32 = 32;

pub type SendResultStorage = Rc<RefCell<Vec<Result<u32, Error>>>>;

pub fn create_send_recorder(
    calculator: &Channel<Calculator, Memory>,
) -> (TaskQueue, SendResultStorage) {
    let tasks = TaskQueue::default();
    let send_records = Rc::new(RefCell::new(Vec::new()));

    calculator.handle({
        let (tasks, send_records) = (tasks.clone(), Rc::clone(&send_records));

        move |count: Count, responder, _next| {
            let send_records = Rc::clone(&send_records);

            tasks.spawn(async move {
                let mut items = responder.start(Phase::Active);

                for number in 1..=count.to {
                    let result = items.send(number).await;
                    let has_error = result.is_err();

                    send_records.borrow_mut().push(result.map(|()| number));
                    if has_error {
                        return;
                    }
                }

                items.end((1..=u64::from(count.to)).sum());
            });
        }
    });
    calculator.handle({
        let tasks = tasks.clone();

        move |_: Sum, stream, _next| tasks.spawn(sum_terms(stream))
    });

    (tasks, send_records)
}

pub fn create_pair() -> (
    Channel<User, Memory>,
    Channel<Calculator, Memory>,
    MemoryQueue,
) {
    let options = ChannelOptions {
        stream_window: Some(WINDOW),
        ..ChannelOptions::default()
    };
    let (user, calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(options);

    (user, calculator, queue)
}

pub type SumExchangeStore = Rc<RefCell<Vec<(IncomingStream<(), i64>, Responder<i64>)>>>;

pub fn store_sum_exchanges(calculator: &Channel<Calculator, Memory>) -> SumExchangeStore {
    let (records, record) = create_recorder();

    calculator.handle(move |_: Sum, (terms, responder), _next| record((terms, responder)));

    records
}
