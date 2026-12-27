mod notifications;
mod requests;
mod responses;
mod streams;

use criterion::{criterion_group, criterion_main};
use notifications::NotificationBenchmark;
use requests::Requests;
use responses::Responses;
use streams::Streams;

const MESSAGES: i64 = 1000;

criterion_group!(
    channel,
    Responses::benchmark_addition,
    Responses::benchmark_validation,
    Responses::benchmark_keyed_bundles,
    NotificationBenchmark::benchmark_log,
    NotificationBenchmark::benchmark_progress,
    Requests::benchmark_fragmentation,
    Requests::benchmark_bursts,
    Requests::benchmark_borrowing,
    Streams::benchmark_response,
    Streams::benchmark_message
);

criterion_main!(channel);
