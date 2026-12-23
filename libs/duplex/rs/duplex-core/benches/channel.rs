use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;

use calculator_provider::{
    Add, CalculatorRouter, Confirm, Count, Divide, Log, Phase, Progress, Quotient, Step, Sum, User,
};
use criterion::{Criterion, criterion_group, criterion_main};
use duplex_core::{Bundle, SendOptions};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::fixtures::{
    Adder, calculator_client, calculator_provider, count_to, sum_terms,
};
use duplex_test_support::future::poll_ready_output;
use duplex_test_support::{Memory, TaskQueue};

const MESSAGES: i64 = 1000;

fn benchmark_responses(criterion: &mut Criterion) {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.seal();
    Adder.attach(&calculator);
    criterion.bench_function("1000 messages and their responses", |bench| {
        bench.iter(|| {
            let response_futures: Vec<_> = (0..MESSAGES)
                .map(|a| user.send(&Add { a, b: 1 }).expect("the channel sends"))
                .collect();

            queue.deliver();
            for response in response_futures {
                black_box(poll_ready_output(response).expect("the provider responds"));
            }
        });
    });
}

fn benchmark_keyed_responses(criterion: &mut Criterion) {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.seal();
    Adder.attach(&calculator);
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
                black_box(poll_ready_output(response).expect("the provider responds"));
            }
        });
    });
}

fn benchmark_notifications(criterion: &mut Criterion) {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.seal();
    calculator.subscribe::<Log>(|log, _next| {
        black_box(log);
    });

    let log = Log {
        text: "a line for the log".into(),
    };

    criterion.bench_function("1000 notifications", |bench| {
        bench.iter(|| {
            for _ in 0..MESSAGES {
                user.send(&log).expect("the channel sends");
            }

            queue.deliver();
        });
    });
}

fn benchmark_nested_notifications(criterion: &mut Criterion) {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.seal();
    user.subscribe::<Progress>(|progress, _next| {
        black_box(progress);
    });

    let step = |name: &str| Step {
        name: name.to_owned(),
        result: Some(Quotient::WithRemainder {
            value: 2,
            remainder: 1,
        }),
        duration: Some(3),
    };
    let progress = Progress {
        phase: Phase::Active,
        done_share: Some(0.5),
        steps: vec![step("divide"), step("add"), step("wait")].into(),
        counts: [("lines".to_owned(), 3)].into_iter().collect(),
        note: Some(Some("almost".to_owned().into())),
        eta: Some(2.5),
    };

    criterion.bench_function("1000 nested notifications", |bench| {
        bench.iter(|| {
            for _ in 0..MESSAGES {
                calculator.send(&progress).expect("the channel sends");
            }

            queue.deliver();
        });
    });
}

fn benchmark_question(criterion: &mut Criterion, name: &str, question: String) {
    let (user, calculator, queue) =
        Memory::create_connected_pair::<calculator_client::User, Calculator>();
    let request = Confirm {
        question: question.into(),
    };

    queue.seal();
    user.handle(
        |request: calculator_client::Confirm<'static>, response, _next| {
            response.respond(request.question.ends_with('?'));
        },
    );
    criterion.bench_function(name, |bench| {
        bench.iter(|| {
            let response = calculator.send(&request).expect("the channel sends");

            queue.deliver();
            assert!(poll_ready_output(response).expect("the client responds"));
        });
    });
}

fn benchmark_fragmented_requests(criterion: &mut Criterion) {
    // Include both sides of the 64 KiB flush threshold. The frame header
    // causes a 64 KiB question to require a second batch.
    for bytes in [
        32,
        4096,
        32 * 1024,
        63 * 1024,
        64 * 1024,
        65 * 1024,
        256 * 1024,
        4095 * 1024,
        4096 * 1024,
        4097 * 1024,
    ] {
        let size = if bytes < 1024 {
            format!("{bytes} byte")
        } else {
            format!("{} KiB", bytes / 1024)
        };
        benchmark_question(
            criterion,
            &format!("a {size} request"),
            format!("{}?", "x".repeat(bytes - 1)),
        );
    }
    // One byte less still requires the 65 request batches of the 4 MiB case.
    benchmark_question(
        criterion,
        "a request one byte below 4 MiB",
        format!("{}?", "x".repeat(4 * 1024 * 1024 - 2)),
    );
    benchmark_question(
        criterion,
        "a 256 KiB multibyte request",
        format!("{}?", "界".repeat((256 * 1024 - 1) / 3)),
    );
}

fn benchmark_request_bursts(criterion: &mut Criterion) {
    let small = Confirm {
        question: format!("{}?", "x".repeat(31)).into(),
    };
    let large = Confirm {
        question: format!("{}?", "x".repeat(1024 * 1024 - 1)).into(),
    };
    for (name, large_index) in [
        ("128 small requests", None),
        ("1 MiB then 128 small requests", Some(0)),
        ("128 small requests then 1 MiB", Some(128)),
    ] {
        let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
        queue.seal();
        user.handle(|request: Confirm<'static>, response, _next| {
            response.respond(request.question.ends_with('?'));
        });
        let mut requests = vec![&small; 128];
        if let Some(index) = large_index {
            requests.insert(index, &large);
        }
        criterion.bench_function(name, |bench| {
            bench.iter(|| {
                let responses: Vec<_> = requests
                    .iter()
                    .map(|&request| calculator.send(request).expect("the channel sends"))
                    .collect();
                queue.deliver();
                for response in responses {
                    assert!(poll_ready_output(response).expect("the client responds"));
                }
            });
        });
    }
}

fn benchmark_borrowed_requests(criterion: &mut Criterion) {
    for size in [256, 4096] {
        let (user, calculator, queue) =
            Memory::create_connected_pair::<calculator_client::User, Calculator>();
        let request = Confirm {
            question: format!("{}?", "x".repeat(size * 1024 - 1)).into(),
        };
        queue.seal();
        user.handle_ref::<calculator_client::Confirm>(|message, response, _| {
            response.respond(message.question.ends_with('?'));
        })
        .expect("first handler");
        criterion.bench_function(&format!("a borrowed {size} KiB request"), |bench| {
            bench.iter(|| {
                let response = calculator.send(&request).expect("the channel sends");
                queue.deliver();
                assert!(poll_ready_output(response).expect("the client responds"));
            });
        });
    }
}

fn benchmark_streamed_response(criterion: &mut Criterion) {
    benchmark_response_items(criterion, "a response of 1000 items", false);
    benchmark_response_items(criterion, "a response of 1000 items using send_all", true);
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
                tasks.spawn(count_to(count.to, Phase::Active, responder));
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
                        *total.borrow_mut() += black_box(item.expect("the streamed item reads"));
                    }
                }
            });
            tasks.run(&queue);
            assert_eq!(*total.borrow(), 500_500);
        });
    });
}

fn benchmark_message_stream(criterion: &mut Criterion) {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.seal();

    let tasks = TaskQueue::default();

    calculator.handle({
        let tasks = tasks.clone();

        move |_: Sum, stream, _next| tasks.spawn(sum_terms(stream))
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
            assert_eq!(poll_ready_output(sum), Ok(500_500));
        });
    });
}

fn benchmark_validated_responses(criterion: &mut Criterion) {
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
                black_box(poll_ready_output(response).expect("the provider responds"));
            }
        });
    });
}

criterion_group!(
    channel,
    benchmark_responses,
    benchmark_validated_responses,
    benchmark_keyed_responses,
    benchmark_notifications,
    benchmark_nested_notifications,
    benchmark_fragmented_requests,
    benchmark_request_bursts,
    benchmark_borrowed_requests,
    benchmark_streamed_response,
    benchmark_message_stream
);

criterion_main!(channel);
