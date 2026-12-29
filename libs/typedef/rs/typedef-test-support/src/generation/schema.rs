use typedef_schema::{
    Field, FillSource, MemberId, Schema, TypeKind, TypeRef, TypeShape, VariantId,
};

pub struct SchemaFixture;

impl SchemaFixture {
    pub fn parse(source: &str) -> Schema {
        Schema::parse(source).expect("the test schema parses")
    }

    pub fn field<'s>(schema: &'s Schema, owner: &str, name: &str) -> &'s Field {
        let declaration = schema
            .find_declaration(owner)
            .expect("the owner is declared");
        let TypeKind::Struct { fields, .. } = &declaration.kind else {
            panic!("{owner} is a struct");
        };

        fields
            .iter()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("field {owner}.{name} is declared"))
    }

    pub fn field_mut<'s>(schema: &'s mut Schema, owner: &str, name: &str) -> &'s mut Field {
        let declaration = schema
            .find_declaration_mut(owner)
            .expect("the owner is declared");
        let TypeKind::Struct { fields, .. } = &mut declaration.kind else {
            panic!("{owner} is a struct");
        };

        fields
            .iter_mut()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("field {owner}.{name} is declared"))
    }

    pub fn field_shape<'s>(schema: &'s Schema, owner: &str, name: &str) -> TypeShape<'s> {
        schema.resolve_shape(&Self::field(schema, owner, name).ty)
    }

    pub fn field_type(schema: &Schema, owner: &str, name: &str) -> TypeRef {
        Self::field(schema, owner, name).ty.clone()
    }

    pub fn set_fill(schema: &mut Schema, owner: &str, name: &str, fill: FillSource) {
        Self::field_mut(schema, owner, name).fill = Some(fill);
    }

    pub fn member_id(schema: &Schema, owner: &str, name: &str) -> MemberId {
        let declaration = schema.find_declaration(owner).expect("enum exists");
        let TypeKind::Enumeration(members) = &declaration.kind else {
            panic!("{owner} is an enum");
        };

        members
            .iter()
            .find(|member| member.name == name)
            .expect("member exists")
            .id
    }

    pub fn variant_id(schema: &Schema, owner: &str, name: &str) -> VariantId {
        let declaration = schema.find_declaration(owner).expect("union exists");
        let TypeKind::Union(variants) = &declaration.kind else {
            panic!("{owner} is a union");
        };

        variants
            .iter()
            .find(|variant| variant.name == name)
            .expect("variant exists")
            .id
    }
}
