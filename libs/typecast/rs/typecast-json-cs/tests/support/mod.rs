use std::path::Path;

use typecast_cs::CsRequirementBuilder;
use typecast_json_cs::JsonCodec;
use typedef_cs::{CsCode, CsCodec};
use typedef_schema::{AdditionTable, RequirementTable, Schema, TypeKind};
use typedef_test_support::GeneratedFixture;

pub struct Support;

impl Support {
    pub fn create_fixture(name: &str, file: &str) -> GeneratedFixture {
        GeneratedFixture::with_path(
            name,
            Path::new(env!("TYPECAST")).join(format!(
                "dotnet/typecast-test-support/src/Generated/Json/{file}.g.cs"
            )),
            "UPDATE_CS",
            "typecast-json-cs",
        )
    }

    pub fn struct_text(schema: &Schema, additions: &AdditionTable, name: &str) -> String {
        let table = RequirementTable::new(schema);
        let requirements = CsRequirementBuilder::new(&table);
        let codec = JsonCodec::new(schema, additions, &requirements);
        let declaration = schema.find_declaration(name).expect("declaration exists");
        let mut code = CsCode::default();

        codec.write_struct_members(&mut code, declaration);

        code.into_text()
    }

    pub fn union_text(schema: &Schema, additions: &AdditionTable, name: &str) -> String {
        let table = RequirementTable::new(schema);
        let requirements = CsRequirementBuilder::new(&table);
        let codec = JsonCodec::new(schema, additions, &requirements);
        let declaration = schema.find_declaration(name).expect("declaration exists");
        let mut code = CsCode::default();

        codec.write_union_members(&mut code, declaration);

        code.into_text()
    }

    pub fn variant_text(
        schema: &Schema,
        additions: &AdditionTable,
        union_name: &str,
        variant_name: &str,
    ) -> String {
        let table = RequirementTable::new(schema);
        let requirements = CsRequirementBuilder::new(&table);
        let codec = JsonCodec::new(schema, additions, &requirements);
        let union = schema.find_declaration(union_name).expect("union exists");
        let TypeKind::Union(variants) = &union.kind else {
            panic!("{union_name} is a union");
        };
        let variant = variants
            .iter()
            .find(|variant| variant.name == variant_name)
            .expect("variant exists");
        let mut code = CsCode::default();

        codec.write_variant_members(&mut code, union, variant);

        code.into_text()
    }

    pub fn enum_text(schema: &Schema, additions: &AdditionTable, name: &str) -> String {
        let table = RequirementTable::new(schema);
        let requirements = CsRequirementBuilder::new(&table);
        let codec = JsonCodec::new(schema, additions, &requirements);
        let declaration = schema.find_declaration(name).expect("declaration exists");
        let mut code = CsCode::default();

        codec.write_enumeration_members(&mut code, declaration);

        code.into_text()
    }
}
