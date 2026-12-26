use criterion::Criterion;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Confirm, User};
use duplex_test_support::future::Executor;

pub(super) struct Requests;

impl Requests {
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
                assert!(Executor::poll_ready_output(response).expect("the client responds"));
            });
        });
    }

    pub(super) fn benchmark_fragmentation(criterion: &mut Criterion) {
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

            Self::benchmark_question(
                criterion,
                &format!("a {size} request"),
                format!("{}?", "x".repeat(bytes - 1)),
            );
        }

        // One byte less still requires the 65 request batches of the 4 MiB case.
        Self::benchmark_question(
            criterion,
            "a request one byte below 4 MiB",
            format!("{}?", "x".repeat(4 * 1024 * 1024 - 2)),
        );
        Self::benchmark_question(
            criterion,
            "a 256 KiB multibyte request",
            format!("{}?", "界".repeat((256 * 1024 - 1) / 3)),
        );
    }

    pub(super) fn benchmark_bursts(criterion: &mut Criterion) {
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
                        assert!(
                            Executor::poll_ready_output(response).expect("the client responds")
                        );
                    }
                });
            });
        }
    }

    pub(super) fn benchmark_borrowing(criterion: &mut Criterion) {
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
                    assert!(Executor::poll_ready_output(response).expect("the client responds"));
                });
            });
        }
    }
}
