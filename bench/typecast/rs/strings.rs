use std::hint::black_box;

use criterion::{Criterion, Throughput};
use typecast_binary::{BinaryReader, BinaryWriter};

pub(super) struct Strings;

impl Strings {
    pub(super) fn benchmark(criterion: &mut Criterion) {
        for (name, pattern) in [
            ("ascii", "abcdefgh"),
            ("latin", "éàüñ"),
            ("cjk", "東京都渋谷区"),
            ("emoji", "🙂🙃"),
        ] {
            for size in [32, 1 << 10, 1 << 20] {
                let text = pattern.repeat((size / pattern.len()).max(1));
                let mut group = criterion.benchmark_group(format!("{name}/{size}"));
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
}
