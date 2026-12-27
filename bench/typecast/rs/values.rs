use std::fmt::Debug;
use std::hint::black_box;

use criterion::{Criterion, Throughput};
use typecast_core::{Codec, Decode, Encode, NEWEST_MINOR};
use typecast_json::{Json, JsonWriter};
use typedef_core::Bytes;

#[path = "../../../libs/typecast/rs/typecast-json/tests/support/declarations.generated.rs"]
#[rustfmt::skip]
#[allow(unused_imports)]
mod declarations;

use declarations::Settings;

const SETTINGS: &str = concat!(
    r#"{"name":"tool","maxChars":160000,"greeting":"hello","level":"Warning","signal":"Hang","#,
    r#""extensions":["src","gs"],"levels":{"Info":"Hang","Error":"Kill"},"#,
    r#""features":{"number-literals":false},"variables":{},"aliases":{"ls":["dir"]},"#,
    r#""lineLimits":{"textPerLine":80,"tagsPerLine":12},"ratio":-0.25}"#,
);

pub(super) struct Values;

impl Values {
    fn benchmark_value<T>(criterion: &mut Criterion, name: &str, value: &T)
    where
        T: Encode<Json> + Decode<Json> + PartialEq + Debug,
    {
        let bytes = Json::to_bytes(value).unwrap();

        assert_eq!(&Json::from_bytes::<T>(&bytes).unwrap(), value);

        let mut group = criterion.benchmark_group(name);

        group.throughput(Throughput::Bytes(bytes.len() as u64));
        group.bench_function("write", |bench| {
            let mut writer: JsonWriter = Json::create_writer(Vec::new(), NEWEST_MINOR);

            bench.iter(|| {
                writer.clear();
                black_box(value).encode(&mut writer).unwrap();
                black_box(writer.as_slice());
            });
        });
        group.bench_function("read", |bench| {
            bench.iter(|| Json::from_bytes::<T>(black_box(&bytes)).unwrap());
        });
    }

    pub(super) fn benchmark_documents(criterion: &mut Criterion) {
        let settings: Settings = Json::from_bytes(SETTINGS.as_bytes()).unwrap();

        Self::benchmark_value(criterion, "settings", &settings);
        Self::benchmark_value(criterion, "settings x1000", &vec![settings; 1000]);
    }

    pub(super) fn benchmark_strings(criterion: &mut Criterion) {
        for (name, pattern) in [
            ("ascii", "abcdefgh"),
            ("multilingual", "abé東🙂"),
            ("escaped", "a line\n\"quoted\"\t"),
        ] {
            for size in [16, 1 << 10, 1 << 20] {
                let text = pattern.repeat(size / pattern.len());

                Self::benchmark_value(criterion, &format!("string {name}/{size}"), &text);
            }
        }
    }

    pub(super) fn benchmark_escape_intervals(criterion: &mut Criterion) {
        const SIZE: usize = 1 << 20;

        for interval in [2_usize, 8, 16, 32, 64, 256, 1024, 1 << 16] {
            for (name, run) in [("ascii", "a"), ("multilingual", "é東🙂")] {
                let mut segment = run.repeat(interval.div_ceil(run.len()));

                segment.push('\n');

                let text = segment.repeat(SIZE / segment.len());

                Self::benchmark_value(
                    criterion,
                    &format!("string {name} escaped every {interval}"),
                    &text,
                );
            }
        }

        let run = "a".repeat(SIZE);

        for (position, text) in [
            ("start", format!("\n{run}")),
            ("middle", format!("{run}\n{run}")),
            ("end", format!("{run}\n")),
        ] {
            Self::benchmark_value(
                criterion,
                &format!("string escaped at the {position}"),
                &text,
            );
        }

        let source =
            "    if (value === \"text\") {\n        return parse(value);\n    }\n".repeat(1 << 14);

        Self::benchmark_value(criterion, "string source code", &source);
    }

    pub(super) fn benchmark_numbers(criterion: &mut Criterion) {
        let count = 0..4096_u16;

        Self::benchmark_value(
            criterion,
            "f32 x4096",
            &count
                .clone()
                .map(|item| f32::from(item) * 1.1)
                .collect::<Vec<_>>(),
        );
        Self::benchmark_value(
            criterion,
            "f64 x4096",
            &count
                .clone()
                .map(|item| f64::from(item) * 1.1)
                .collect::<Vec<_>>(),
        );
        Self::benchmark_value(
            criterion,
            "u32 x4096",
            &count.map(|item| u32::from(item) * 7919).collect::<Vec<_>>(),
        );
    }

    pub(super) fn benchmark_bytes(criterion: &mut Criterion) {
        for size in [32, 1 << 10, 1 << 20] {
            let value = Bytes((0..=255).cycle().take(size).collect());

            Self::benchmark_value(criterion, &format!("bytes/{size}"), &value);
        }
    }
}
