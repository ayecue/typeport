use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;

use criterion::Criterion;
use duplex_test_support::fixtures::CalculatorStreamFixture;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Count, Phase, Sum, User};
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, TaskQueue};

pub(super) struct Streams;

impl Streams {
    pub(super) fn benchmark_response(criterion: &mut Criterion) {
        Self::benchmark_response_items(criterion, "a response of 1000 items", false);
        Self::benchmark_response_items(criterion, "a response of 1000 items using send_all", true);
    }

    fn benchmark_response_items(criterion: &mut Criterion, name: &str, send_all: bool) {
        let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

        queue.seal();

        let tasks = TaskQueue::default();

        calculator.handle({
            let tasks = tasks.clone();

            move |count: Count, responder, _next| {
                if send_all {
                    tasks.spawn(async move {
                        let mut items = responder.start(Phase::Active);

                        items
                            .send_all(1..=count.to)
                            .await
                            .expect("the channel sends");
                        items.end((1..=u64::from(count.to)).sum());
                    });
                } else {
                    tasks.spawn(CalculatorStreamFixture::count_to(
                        count.to,
                        Phase::Active,
                        responder,
                    ));
                }
            }
        });
        criterion.bench_function(name, |bench| {
            bench.iter(|| {
                let mut stream = user.send(&Count { to: 1000 }).expect("the channel sends");
                let total = Rc::new(RefCell::new(0));

                tasks.spawn({
                    let total = Rc::clone(&total);

                    async move {
                        while let Some(item) = stream.next().await {
                            *total.borrow_mut() +=
                                black_box(item.expect("the streamed item reads"));
                        }
                    }
                });
                tasks.run(&queue);
                assert_eq!(*total.borrow(), 500_500);
            });
        });
    }

    pub(super) fn benchmark_message(criterion: &mut Criterion) {
        let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

        queue.seal();

        let tasks = TaskQueue::default();

        calculator.handle({
            let tasks = tasks.clone();

            move |_: Sum, stream, _next| tasks.spawn(CalculatorStreamFixture::sum_terms(stream))
        });
        criterion.bench_function("a stream of 1000 items after a message", |bench| {
            bench.iter(|| {
                let (mut terms, sum) = user.send(&Sum {}).expect("the channel sends");

                tasks.spawn(async move {
                    for term in 1..=1000 {
                        terms.send(&term).await.expect("the channel sends");
                    }

                    terms.finish().await.expect("the stream ends");
                });
                tasks.run(&queue);
                assert_eq!(Executor::poll_ready_output(sum), Ok(500_500));
            });
        });
    }
}
