use super::{
    Constant, FieldId, Import, MemberId, Schema, Span, TagDeclaration, TypeDeclaration, VariantId,
};
use crate::error::DefinitionError;
use crate::imports::{ImportLink, ImportResolver};

/// Model construction shared by source parsing and direct history readers.
#[derive(Debug, Default)]
pub struct SchemaBuilder {
    pub(crate) schema: Schema,
    fields: u32,
    variants: u32,
    members: u32,
}

impl SchemaBuilder {
    #[must_use]
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn schema_mut(&mut self) -> &mut Schema {
        &mut self.schema
    }

    pub fn push_import(&mut self, import: Import) {
        self.schema.imports.push(import);
    }

    pub fn push_constant(&mut self, constant: Constant) {
        self.schema.push_constant(constant);
    }

    pub fn push_tag(&mut self, declaration: TagDeclaration) {
        self.schema.push_tag(declaration);
    }

    pub fn push_type(&mut self, declaration: TypeDeclaration) {
        self.schema.push_type(declaration);
    }

    pub fn use_typedef(&mut self, span: Span) {
        self.schema.uses_typedef = true;
        for declaration in TagDeclaration::create_typedef_tags(span) {
            self.push_tag(declaration);
        }
    }

    pub fn allocate_field_id(&mut self) -> FieldId {
        let id = FieldId(self.fields);

        self.fields += 1;

        id
    }

    pub fn allocate_variant_id(&mut self) -> VariantId {
        let id = VariantId(self.variants);

        self.variants += 1;

        id
    }

    pub fn allocate_member_id(&mut self) -> MemberId {
        let id = MemberId(self.members);

        self.members += 1;

        id
    }

    pub fn link_imports<R: ImportResolver>(
        &mut self,
        resolver: &mut R,
    ) -> Result<(), DefinitionError> {
        for index in 0..self.schema.imports.len() {
            let mut import = self.schema.imports[index].clone();
            let import_version = resolver.resolve(&import)?;

            import.version = import_version.version;
            self.schema.imports[index].version = import_version.version;
            ImportLink::new(&import, &import_version, self).apply()?;
        }

        Ok(())
    }

    pub fn add_overlays(&mut self) {
        self.schema.add_overlays();
    }

    #[must_use]
    pub fn into_schema(self) -> Schema {
        self.schema
    }
}
