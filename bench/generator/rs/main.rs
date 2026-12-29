use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, Schema, SchemaModule};
use typeport_generator_cs::{CsGenerator, CsOptions};
use typeport_generator_greyscript::{GreyScriptGenerator, GreyScriptOptions};
use typeport_generator_rs::{RsGenerator, RsOptions};
use typeport_generator_ts::{TsGenerator, TsOptions};

struct GeneratorBenchmark;

impl GeneratorBenchmark {
    fn benchmark_schema<G: DefinitionGenerator>(
        criterion: &mut Criterion,
        generator: &G,
        module: &SchemaModule<'_>,
        options: &G::Options,
    ) {
        let files = generator
            .generate_schema(module, options)
            .expect("the generator emits code");
        let bytes: usize = files.iter().map(|file| file.text.len()).sum();

        assert!(bytes > 0);

        let mut group = criterion.benchmark_group(generator.name());

        group.throughput(Throughput::Bytes(bytes as u64));
        group.bench_function(module.source.as_str(), |bench| {
            bench.iter(|| {
                generator
                    .generate_schema(black_box(module), options)
                    .unwrap()
            });
        });
    }

    fn benchmark(criterion: &mut Criterion) {
        let declarations = Schema::parse(include_str!(
            "../../../tests/typedef/fixtures/declarations.schema"
        ))
        .unwrap();
        let module = SchemaModule::from_schema(
            ModuleName::new("declarations"),
            &declarations,
            "declarations",
        )
        .with_codecs(CodecSet::new(["binary", "json"]));

        Self::benchmark_schema(criterion, &RsGenerator, &module, &RsOptions::default());
        Self::benchmark_schema(criterion, &CsGenerator, &module, &CsOptions::default());
        Self::benchmark_schema(criterion, &TsGenerator, &module, &TsOptions::default());

        let conversion = Schema::parse(include_str!(
            "../../../tests/typedef/fixtures/conversion/model.schema"
        ))
        .unwrap();
        let module =
            SchemaModule::from_schema(ModuleName::new("conversion"), &conversion, "conversion")
                .with_codecs(CodecSet::new(["termbase"]));
        let options = GreyScriptOptions::default()
            .with_encoders(&["Event"])
            .with_decoders(&["Event"]);

        Self::benchmark_schema(criterion, &GreyScriptGenerator, &module, &options);
    }
}

criterion_group!(generators, GeneratorBenchmark::benchmark);
criterion_main!(generators);
