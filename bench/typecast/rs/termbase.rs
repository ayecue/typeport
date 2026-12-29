use std::fmt::Debug;
use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use typecast_core::{Codec, Decode, Encode, NEWEST_MINOR};
use typecast_termbase::{Termbase, TermbaseReader, TermbaseWriter};
use typecast_test_support::termbase::scene::create_scene;

fn benchmark_value<T>(criterion: &mut Criterion, name: &str, value: &T)
where
    T: Encode<Termbase> + Decode<Termbase> + PartialEq + Debug,
{
    let bytes = Termbase::to_bytes(value).unwrap();

    assert_eq!(&Termbase::from_bytes::<T>(&bytes).unwrap(), value);

    let mut group = criterion.benchmark_group(name);

    group.throughput(Throughput::Bytes(bytes.len() as u64));
    group.bench_function("write", |bench| {
        bench.iter(|| {
            let mut writer: TermbaseWriter = Termbase::create_writer(Vec::new(), NEWEST_MINOR);

            black_box(value).encode(&mut writer).unwrap();

            black_box(Termbase::into_bytes(writer))
        });
    });
    group.bench_function("read", |bench| {
        bench.iter(|| Termbase::from_bytes::<T>(black_box(&bytes)).unwrap());
    });
}

fn benchmark_documents(criterion: &mut Criterion) {
    let value = create_scene();

    benchmark_value(criterion, "scene", &value);
    benchmark_value(criterion, "scene x1000", &vec![value; 1000]);
}

fn benchmark_strings(criterion: &mut Criterion) {
    for (name, pattern) in [
        ("ascii", "abcdefgh"),
        ("multilingual", "abé東🙂"),
        ("escaped", "a line\n~tilde\r\u{7}\u{1b}"),
    ] {
        for size in [16, 1 << 10, 1 << 20] {
            let text = pattern.repeat((size / pattern.len()).max(1));

            benchmark_value(criterion, &format!("string {name}/{size}"), &text);
        }
    }
}

fn benchmark_numbers(criterion: &mut Criterion) {
    let count = 0..4096_u16;

    benchmark_value(
        criterion,
        "f64 x4096",
        &count
            .clone()
            .map(|item| f64::from(item) * 1.1)
            .collect::<Vec<_>>(),
    );
    benchmark_value(
        criterion,
        "u32 x4096",
        &count
            .clone()
            .map(|item| u32::from(item) * 7919)
            .collect::<Vec<_>>(),
    );
    benchmark_value(
        criterion,
        "u64 x4096",
        &count
            .map(|item| u64::from(item) * 1_000_000_007)
            .collect::<Vec<_>>(),
    );
}

fn benchmark_units(criterion: &mut Criterion) {
    let values: Vec<u16> = (0..4096_u16).map(|item| item.wrapping_mul(17)).collect();
    let mut writer = TermbaseWriter::new();

    writer.write_units(&values).unwrap();

    let encoded = format!("{}|{}", writer.values(), writer.buffer());
    let mut group = criterion.benchmark_group("units u16 x4096");

    group.throughput(Throughput::Bytes(encoded.len() as u64));
    group.bench_function("write", |bench| {
        bench.iter(|| {
            let mut writer = TermbaseWriter::new();

            writer.write_units(black_box(&values)).unwrap();

            black_box((writer.values().len(), writer.buffer().len()))
        });
    });
    group.bench_function("read", |bench| {
        let (nums, strs) = encoded.split_once('|').unwrap();

        bench.iter(|| {
            let mut reader = TermbaseReader::new(black_box(nums), black_box(strs));
            let decoded: Vec<u16> = reader.read_units().unwrap();

            reader.verify_end().unwrap();

            decoded
        });
    });
}

criterion_group!(
    termbase,
    benchmark_documents,
    benchmark_strings,
    benchmark_numbers,
    benchmark_units
);

criterion_main!(termbase);
