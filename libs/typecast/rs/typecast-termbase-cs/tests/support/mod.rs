use typecast_termbase_cs::TermbaseCodec;
use typecast_termbase_layout::TermbaseLayout;
use typedef_cs::{CsCode, CsCodec};
use typedef_schema::{Schema, TypeKind};

pub struct Support;

impl Support {
    pub fn struct_members(
        schema: &Schema,
        additions: &typedef_schema::AdditionTable,
        name: &str,
    ) -> String {
        let layout = TermbaseLayout::new(schema, additions).expect("the layout builds");
        let codec = TermbaseCodec::new(&layout);
        let declaration = schema.find_declaration(name).expect("declaration exists");
        let mut code = CsCode::default();

        codec.write_struct_members(&mut code, declaration);

        code.into_text()
    }

    pub fn union_members(
        schema: &Schema,
        additions: &typedef_schema::AdditionTable,
        name: &str,
    ) -> String {
        let layout = TermbaseLayout::new(schema, additions).expect("the layout builds");
        let codec = TermbaseCodec::new(&layout);
        let declaration = schema.find_declaration(name).expect("declaration exists");
        let mut code = CsCode::default();

        codec.write_union_members(&mut code, declaration);

        code.into_text()
    }

    pub fn variant_members(
        schema: &Schema,
        additions: &typedef_schema::AdditionTable,
        union_name: &str,
        variant_name: &str,
    ) -> String {
        let layout = TermbaseLayout::new(schema, additions).expect("the layout builds");
        let codec = TermbaseCodec::new(&layout);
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

    pub fn enumeration_members(
        schema: &Schema,
        additions: &typedef_schema::AdditionTable,
        name: &str,
    ) -> String {
        let layout = TermbaseLayout::new(schema, additions).expect("the layout builds");
        let codec = TermbaseCodec::new(&layout);
        let declaration = schema.find_declaration(name).expect("declaration exists");
        let mut code = CsCode::default();

        codec.write_enumeration_members(&mut code, declaration);

        code.into_text()
    }
}
