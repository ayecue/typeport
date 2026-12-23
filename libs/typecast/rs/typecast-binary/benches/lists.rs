use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use typecast_binary::{Binary, BinaryReader, BinaryWriter};
use typecast_core::{Decode, Encode};
use typedef_core::{Fixed32, Fixed64};

fn benchmark_list<T: Encode<Binary> + Decode<Binary> + Copy>(
    criterion: &mut Criterion,
    name: &str,
    value: T,
) {
    for count in [16, 4096] {
        let items = vec![value; count];
        let mut writer = BinaryWriter::new();
        let mut group = criterion.benchmark_group(format!("{name}/{count}"));

        group.bench_function("scalar", |bench| {
            bench.iter(|| {
                writer.clear();
                let values = black_box(&items);
                writer.write_length(values.len()).unwrap();
                for item in values {
                    item.encode(&mut writer).unwrap();
                }
                black_box(writer.as_slice());
            });
        });
        group.bench_function("list", |bench| {
            bench.iter(|| {
                writer.clear();
                Encode::<Binary>::encode(black_box(&items), &mut writer).unwrap();
                black_box(writer.as_slice());
            });
        });
        writer.clear();
        Encode::<Binary>::encode(&items, &mut writer).unwrap();
        let bytes = writer.as_slice();
        group.bench_function("decode scalar", |bench| {
            bench.iter(|| {
                let mut reader = BinaryReader::new(black_box(bytes));
                let (length, capacity) = reader.read_length_and_capacity().unwrap();
                let mut values = Vec::with_capacity(capacity);
                for _ in 0..length {
                    values.push(T::decode(&mut reader).unwrap());
                }
                black_box(values)
            });
        });
        group.bench_function("decode list", |bench| {
            bench.iter(|| {
                let mut reader = BinaryReader::new(black_box(bytes));
                black_box(<Vec<T> as Decode<Binary>>::decode(&mut reader).unwrap())
            });
        });
    }
}

fn benchmark_lists(criterion: &mut Criterion) {
    benchmark_list(criterion, "u8", 77_u8);
    benchmark_list(criterion, "i8", -73_i8);
    benchmark_list(criterion, "bool", true);
    benchmark_list(criterion, "f32", 1.23_f32);
    benchmark_list(criterion, "f64", 1.23_f64);
    benchmark_list(criterion, "fixed32", Fixed32(42));
    benchmark_list(criterion, "fixed64", Fixed64(42));
    benchmark_list(criterion, "u32", 1337_u32);
}

criterion_group!(benches, benchmark_lists);
criterion_main!(benches);
