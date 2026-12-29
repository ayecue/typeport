use std::hint::black_box;

use criterion::Criterion;
use duplex_channel::SendOptions;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_provider::{
    Add, Calculator, CalculatorRouter, Divide, Quotient, User,
};
use duplex_test_support::future::Executor;
use duplex_transport::Bundle;

use super::MESSAGES;

pub(super) struct Responses;

impl Responses {
    pub(super) fn benchmark_addition(criterion: &mut Criterion) {
        let (user, _calculator, queue) = Memory::configure_pair::<User, Calculator>(|provider| {
            Adder.attach(provider);
        });

        queue.seal();

        criterion.bench_function("1000 messages and their responses", |bench| {
            bench.iter(|| {
                let response_futures: Vec<_> = (0..MESSAGES)
                    .map(|a| user.send(&Add { a, b: 1 }).expect("the channel sends"))
                    .collect();

                queue.deliver();
                for response in response_futures {
                    black_box(
                        Executor::poll_ready_output(response).expect("the provider responds"),
                    );
                }
            });
        });
    }

    pub(super) fn benchmark_validation(criterion: &mut Criterion) {
        let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

        queue.seal();
        calculator.handle(|divide: Divide, response, _next| {
            response.respond(Quotient::Exact {
                value: divide.dividend / divide.divisor,
            });
        });
        criterion.bench_function("1000 validated messages and their responses", |bench| {
            bench.iter(|| {
                let response_futures: Vec<_> = (0..MESSAGES)
                    .map(|dividend| {
                        user.send(&Divide {
                            dividend,
                            divisor: 1,
                            precision: Some(4),
                        })
                        .expect("the channel sends")
                    })
                    .collect();

                queue.deliver();
                for response in response_futures {
                    black_box(
                        Executor::poll_ready_output(response).expect("the provider responds"),
                    );
                }
            });
        });
    }

    pub(super) fn benchmark_keyed_bundles(criterion: &mut Criterion) {
        let (user, _calculator, queue) = Memory::configure_pair::<User, Calculator>(|provider| {
            Adder.attach(provider);
        });

        queue.seal();

        criterion.bench_function("1000 messages each in a bundle of its own", |bench| {
            bench.iter(|| {
                let response_futures: Vec<_> = (0..MESSAGES)
                    .map(|a| {
                        let options = SendOptions {
                            bundle: Some(Bundle::Key(
                                u32::try_from(a).expect("the message number fits a bundle key") + 1,
                            )),
                        };

                        user.send_with(&Add { a, b: 1 }, options)
                            .expect("the channel sends")
                    })
                    .collect();

                queue.deliver();
                for response in response_futures {
                    black_box(
                        Executor::poll_ready_output(response).expect("the provider responds"),
                    );
                }
            });
        });
    }
}
