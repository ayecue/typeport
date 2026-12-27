use std::path::Path;
use std::{env, fs};

use typecast_binary::{Binary, DecodeFailure, Error};
use typecast_core::Codec;
use typedef_schema::{Schema, VersionHistory};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_cs::{CsGenerator, CsOptions};
use typeport_generator_rs::{RsGenerator, RsOptions};
use typeport_generator_ts::{TsGenerator, TsOptions};

#[rustfmt::skip]
#[path = "../../../../libs/typecast/rs/typecast-json/tests/support/ruler.generated.rs"]
mod ruler;

#[test]
fn should_generate_the_compiled_bindings_from_the_same_history() {
    let history =
        VersionHistory::<Schema>::load(Path::new("../../typedef/fixtures/ruler")).unwrap();
    let version = history.latest().unwrap();
    let module = SchemaModule::new(
        ModuleName::new("ruler"),
        &version.definition,
        &version.additions,
        format!("ruler {}", version.version),
    )
    .with_codecs(CodecSet::new(["binary"]))
    .with_encoding_revision(version.encoding_revision);
    let cs = CsOptions::default().with_namespace("Typeport.Typecast.Binary.Tests.{Name}Schema");
    let ts = TsOptions::default()
        .with_package("@typeport/typecast-binary", "../src/index.js")
        .with_suffix(".generated");

    assert_eq!(
        CsGenerator.generate_schema(&module, &cs).unwrap()[0].text,
        include_str!("../../../../libs/typecast/dotnet/typecast-binary/tests/Generated/Ruler.g.cs")
    );
    assert_eq!(
        TsGenerator.generate_schema(&module, &ts).unwrap()[0].text,
        include_str!("../../../../libs/typecast/ts/typecast-binary/test/ruler.generated.ts")
    );

    let module = module.with_codecs(CodecSet::new(["binary", "json"]));

    assert_eq!(
        RsGenerator
            .generate_schema(&module, &RsOptions::default())
            .unwrap()[0]
            .text,
        include_str!("../../../../libs/typecast/rs/typecast-json/tests/support/ruler.generated.rs")
    );
}

#[test]
fn should_encode_the_declared_units_in_order() {
    let units = vec![ruler::Unit::Centimeter, ruler::Unit::Inch];
    let bytes = Binary::to_bytes(&units).unwrap();

    assert_eq!(bytes, [2, 0, 1]);
    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        fs::write(Path::new(&folder).join("units.bin"), bytes).unwrap();
    }

    assert_eq!(
        Binary::from_bytes::<Vec<ruler::Unit>>(&[2, 0, 1]).unwrap(),
        units
    );
}

#[test]
fn should_reject_an_undeclared_unit() {
    assert_eq!(
        Binary::from_bytes::<ruler::Unit>(&[2]),
        Err(Error::Decode(DecodeFailure::UnknownMember {
            value: 2,
            name: "Unit"
        }))
    );
}
