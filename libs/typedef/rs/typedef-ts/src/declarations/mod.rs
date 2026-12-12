mod enumeration;
mod field_member_builder;
pub(crate) mod metadata;
mod overlay;
mod structure;
mod union;

pub use field_member_builder::TsFieldMemberBuilder;
use oxc_ast::ast::Statement;
use typedef_schema::{Constant, Schema, TypeDeclaration, TypeKind};

use crate::codec::TsCodec;
use crate::declarations::metadata::TsMetadata;
use crate::type_mapper::TsTypeMapper;

pub const BODY_KEY: &str = "BODY";
pub const VALUE_PROPERTY: &str = "value";
const BODY_PARAMETER: &str = "body";
const FIELDS_INTERFACE: &str = "Fields";
const INIT_INTERFACE: &str = "Init";

pub struct TsDeclarationBuilder<'r, 't, 'a> {
    types: &'r TsTypeMapper<'t, 'a>,
    schema: &'t Schema,
    metadata: TsMetadata<'r, 't, 'a>,
    codecs: Vec<&'r dyn TsCodec<'a>>,
}

impl<'r, 't, 'a> TsDeclarationBuilder<'r, 't, 'a> {
    #[must_use]
    pub fn new(types: &'r TsTypeMapper<'t, 'a>, schema: &'t Schema) -> Self {
        Self {
            types,
            schema,
            metadata: TsMetadata::new(types, schema),
            codecs: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_codec(mut self, codec: &'r dyn TsCodec<'a>) -> Self {
        self.codecs.push(codec);

        self
    }

    #[must_use]
    pub fn generate_declarations(&self) -> Vec<Statement<'a>> {
        let schema = self.schema;
        let mut statements: Vec<Statement<'a>> = schema
            .constants()
            .iter()
            .filter(|constant| constant.origin.is_none())
            .map(|constant| self.generate_constant(constant))
            .collect();

        for declaration in schema
            .types()
            .iter()
            .filter(|declaration| declaration.origin.is_none())
        {
            statements.extend(self.generate_declaration(declaration));
        }

        statements
    }

    #[must_use]
    pub fn generate_declaration(&self, declaration: &'t TypeDeclaration) -> Vec<Statement<'a>> {
        match &declaration.kind {
            TypeKind::Struct { fields, .. } => self.generate_structure(declaration, fields),
            TypeKind::Union(variants) => self.generate_union(declaration, variants),
            TypeKind::Enumeration(members) => self.generate_enumeration(declaration, members),
        }
    }

    #[must_use]
    pub fn generate_constant(&self, constant: &Constant) -> Statement<'a> {
        let ts = self.types.ts();
        let schema = self.schema;
        let value = schema
            .resolve_value(&constant.value, &constant.ty)
            .expect("SchemaCheck verifies that constants match their types");

        ts.create_exported_const(
            ts.attach_docs(&constant.docs),
            &constant.name,
            self.types
                .map_value(&value, &schema.resolve_shape(&constant.ty)),
        )
    }
}
