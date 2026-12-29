use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use typedef_schema::{AdditionTable, Schema, TypeFingerprint};

struct Schemas;

impl Schemas {
    fn benchmark(criterion: &mut Criterion) {
        for (name, source) in [
            (
                "strings",
                include_str!("../../../tests/typedef/fixtures/strings.schema"),
            ),
            (
                "declarations",
                include_str!("../../../tests/typedef/fixtures/declarations.schema"),
            ),
        ] {
            let schema = Schema::parse(source).expect("the fixture parses");
            let mut group = criterion.benchmark_group(name);

            group.throughput(Throughput::Bytes(source.len() as u64));
            group.bench_function("parse", |bench| {
                bench.iter(|| Schema::parse(black_box(source)).unwrap());
            });
            group.throughput(Throughput::Elements(schema.types().len() as u64));
            group.bench_function("fingerprint", |bench| {
                bench.iter(|| {
                    TypeFingerprint::hash_schema(black_box(&schema), &AdditionTable::EMPTY)
                });
            });
        }
    }
}

criterion_group!(schemas, Schemas::benchmark);
criterion_main!(schemas);
