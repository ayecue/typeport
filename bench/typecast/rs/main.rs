mod lists;
mod strings;
mod values;

use criterion::{criterion_group, criterion_main};
use lists::ListBenchmark;
use strings::Strings;
use values::Values;

criterion_group!(
    codecs,
    ListBenchmark::benchmark,
    Strings::benchmark,
    Values::benchmark_documents,
    Values::benchmark_strings,
    Values::benchmark_escape_intervals,
    Values::benchmark_numbers,
    Values::benchmark_bytes
);

criterion_main!(codecs);
