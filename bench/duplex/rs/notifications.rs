use std::hint::black_box;

use criterion::Criterion;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_provider::{
    Calculator, Log, Phase, Progress, Quotient, Step, User,
};

use super::MESSAGES;

pub(super) struct NotificationBenchmark;

impl NotificationBenchmark {
    pub(super) fn benchmark_log(criterion: &mut Criterion) {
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

    pub(super) fn benchmark_progress(criterion: &mut Criterion) {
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
}
