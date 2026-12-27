use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::{Channel, ChannelOptions, IncomingStream, Responder};
use duplex_client::ClientChannel;
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::CalculatorStreamFixture;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Count, Phase, Sum};
use duplex_test_support::{Memory, MemoryQueue, Recorder, TaskQueue};
use duplex_transport::Error;

pub const WINDOW: u32 = 32;

pub type SendResultStorage = Rc<RefCell<Vec<Result<u32, Error>>>>;
pub type SumExchangeStore = Rc<RefCell<Vec<(IncomingStream<(), i64>, Responder<i64>)>>>;

pub struct StreamFixture;

impl StreamFixture {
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

            move |_: Sum, stream, _next| tasks.spawn(CalculatorStreamFixture::sum_terms(stream))
        });

        (tasks, send_records)
    }

    pub fn create_pair() -> (
        ClientChannel<User, Memory>,
        ProviderChannel<Calculator, Memory>,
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

    pub fn store_sum_exchanges(
        calculator: &Channel<Calculator, impl duplex_transport::Driver>,
    ) -> SumExchangeStore {
        let (records, record) = Recorder::create();

        calculator.handle(move |_: Sum, (terms, responder), _next| record((terms, responder)));

        records
    }
}
