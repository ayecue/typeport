use std::collections::BTreeMap;
use std::fmt::Debug;
use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use typecast_binary::{Binary, BinaryReader, BinaryWriter};
use typecast_core::{Codec, Decode, Encode, NEWEST_MINOR};
use typecast_test_support::binary::declarations::{Level, LineLimits, Settings, Signal};
use typedef_core::{Bytes, Fixed32, Fixed64};

fn benchmark_value<T>(criterion: &mut Criterion, name: &str, value: &T)
where
    T: Encode<Binary> + Decode<Binary> + PartialEq + Debug,
{
    let bytes = Binary::to_bytes(value).unwrap();

    assert_eq!(&Binary::from_bytes::<T>(&bytes).unwrap(), value);

    let mut group = criterion.benchmark_group(name);

    group.throughput(Throughput::Bytes(bytes.len() as u64));
    group.bench_function("write", |bench| {
        let mut writer: BinaryWriter = Binary::create_writer(Vec::new(), NEWEST_MINOR);

        bench.iter(|| {
            writer.clear();
            black_box(value).encode(&mut writer).unwrap();
            black_box(writer.as_slice());
        });
    });
    group.bench_function("write owned", |bench| {
        bench.iter(|| black_box(Binary::to_bytes(black_box(value)).unwrap()));
    });
    group.bench_function("read", |bench| {
        bench.iter(|| Binary::from_bytes::<T>(black_box(&bytes)).unwrap());
    });
}

fn benchmark_documents(criterion: &mut Criterion) {
    let settings = Settings {
        level: Some(Level::Warning),
        signal: Signal::Hang,
        levels: BTreeMap::from([(Level::Info, Signal::Hang), (Level::Error, Signal::Kill)]),
        aliases: Some(BTreeMap::from([("ls".to_owned(), vec!["dir".to_owned()])])),
        line_limits: Some(LineLimits {
            text_per_line: 80,
            tags_per_line: Some(12),
        }),
        ratio: -0.25,
        ..Settings::default()
    };

    benchmark_value(criterion, "settings", &settings);
    benchmark_value(criterion, "settings x1000", &vec![settings; 1000]);
}

fn benchmark_list<T: Encode<Binary> + Decode<Binary> + Copy + PartialEq + Debug>(
    criterion: &mut Criterion,
    name: &str,
    value: T,
) {
    let write_scalars = |writer: &mut BinaryWriter, values: &[T]| {
        writer.write_length(values.len()).unwrap();
        for item in values {
            item.encode(writer).unwrap();
        }
    };
    let read_scalars = |reader: &mut BinaryReader<'_>| {
        let (length, capacity) = reader.read_length_and_capacity().unwrap();
        let mut values = Vec::with_capacity(capacity);

        for _ in 0..length {
            values.push(T::decode(reader).unwrap());
        }

        values
    };

    for count in [16, 4096] {
        let items = vec![value; count];
        let mut scalar_writer = BinaryWriter::new();

        // Lists can pack items together, as booleans do with one bit per item.
        write_scalars(&mut scalar_writer, &items);

        let scalar_bytes = scalar_writer.as_slice();
        let list_bytes = Binary::to_bytes(&items).unwrap();
        let mut reader = BinaryReader::new(scalar_bytes);

        assert_eq!(read_scalars(&mut reader), items);
        reader.verify_end().unwrap();
        assert_eq!(Binary::from_bytes::<Vec<T>>(&list_bytes).unwrap(), items);

        let mut writer = BinaryWriter::new();
        let mut group = criterion.benchmark_group(format!("{name}/{count}"));

        group.throughput(Throughput::Elements(count as u64));
        group.bench_function("scalar", |bench| {
            bench.iter(|| {
                writer.clear();
                write_scalars(&mut writer, black_box(&items));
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
        group.bench_function("decode scalar", |bench| {
            bench.iter(|| {
                let mut reader = BinaryReader::new(black_box(scalar_bytes));

                black_box(read_scalars(&mut reader))
            });
        });
        group.bench_function("decode list", |bench| {
            bench.iter(|| {
                let mut reader = BinaryReader::new(black_box(list_bytes.as_slice()));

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
    benchmark_list(criterion, "u64", 1_000_000_007_u64);
}

fn benchmark_strings(criterion: &mut Criterion) {
    for (name, pattern) in [
        ("ascii", "abcdefgh"),
        ("latin", "éàüñ"),
        ("cjk", "東京都渋谷区"),
        ("emoji", "🙂🙃"),
    ] {
        for size in [32, 1 << 10, 1 << 20] {
            let text = pattern.repeat((size / pattern.len()).max(1));
            let mut group = criterion.benchmark_group(format!("string {name}/{size}"));
            let mut writer = BinaryWriter::new();

            group.throughput(Throughput::Bytes(text.len() as u64));
            group.bench_function("write utf8", |bench| {
                bench.iter(|| {
                    writer.clear();
                    writer.write_string(black_box(&text)).unwrap();
                    black_box(writer.as_slice());
                });
            });

            // A Criterion filter can skip either write benchmark.
            writer.clear();
            writer.write_string(&text).unwrap();

            let utf8 = writer.as_slice();

            group.bench_function("read utf8", |bench| {
                bench.iter(|| BinaryReader::new(black_box(utf8)).read_string().unwrap());
            });
            group.bench_function("write utf16le", |bench| {
                bench.iter(|| {
                    writer.clear();
                    writer.write_utf16_le(black_box(&text)).unwrap();
                    black_box(writer.as_slice());
                });
            });

            writer.clear();
            writer.write_utf16_le(&text).unwrap();

            let utf16 = writer.as_slice();

            assert_eq!(BinaryReader::new(utf16).read_utf16_le().unwrap(), text);
            group.bench_function("read utf16le", |bench| {
                bench.iter(|| BinaryReader::new(black_box(utf16)).read_utf16_le().unwrap());
            });
        }
    }
}

fn benchmark_bytes(criterion: &mut Criterion) {
    for size in [32, 1 << 10, 1 << 20] {
        let value = Bytes((0..=255).cycle().take(size).collect());

        benchmark_value(criterion, &format!("bytes/{size}"), &value);
    }
}

criterion_group!(
    binary,
    benchmark_documents,
    benchmark_lists,
    benchmark_strings,
    benchmark_bytes
);

criterion_main!(binary);
