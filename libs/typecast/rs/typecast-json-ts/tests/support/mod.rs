use std::path::Path;

use typedef_schema::{AdditionTable, Schema};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_ts::{TsGenerator, TsOptions};

pub struct Support;

impl Support {
    pub fn create_options() -> TsOptions {
        TsOptions::default()
            .with_package("@typeport/typecast-json", "../src/index.js")
            .with_suffix(".generated")
    }

    pub fn create_fixture(name: &str) -> GeneratedFixture {
        GeneratedFixture::with_path(
            name,
            Path::new(env!("TYPECAST")).join(format!("ts/typecast-json/test/{name}.generated.ts")),
            "UPDATE_TS",
            "typecast-json-ts",
        )
    }

    pub fn json_members(text: &str, name: &str) -> String {
        let (_, class) = text
            .split_once(&format!("export class {name} {{"))
            .expect("class");
        let (body, _) = class.split_once("\n}").expect("end of class");
        let start = body
            .find("static readonly jsonFields")
            .expect("JSON fields");

        body[start..]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn generate_text(schema: &Schema, additions: &AdditionTable, name: &str) -> String {
        let module = SchemaModule::new(
            ModuleName::new(name),
            schema,
            additions,
            format!("{name} 1.0"),
        )
        .with_codecs(CodecSet::new(["json"]));
        let options = TsOptions::default().with_package("@typeport/typecast-json", "@custom/json");

        TsGenerator
            .generate_schema(&module, &options)
            .expect("the JSON schema generates")
            .remove(0)
            .text
    }
}
