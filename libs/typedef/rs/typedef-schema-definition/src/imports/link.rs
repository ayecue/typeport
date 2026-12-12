use std::collections::HashSet;

use super::ImportedSchema;
use crate::error::DefinitionError;
use crate::model::{
    Constant, Field, Import, Literal, Member, Payload, Schema, SchemaBuilder, TagDeclaration,
    TypeDeclaration, TypeKind, TypeOrigin, TypeRef, Variant,
};
use crate::version::AdditionTable;

/// Declares an imported version's items under the import's alias with new IDs; an item reached through two imports
/// is declared once.
pub(crate) struct ImportLink<'a> {
    import: &'a Import,
    import_schema: &'a Schema,
    import_additions: &'a AdditionTable,
    parser: &'a mut SchemaBuilder,
    import_names: HashSet<&'a str>,
}

impl<'a> ImportLink<'a> {
    pub(crate) fn new(
        import: &'a Import,
        import_version: &'a ImportedSchema,
        parser: &'a mut SchemaBuilder,
    ) -> Self {
        let import_schema = &import_version.schema;
        let import_names = import_schema
            .types()
            .iter()
            .map(|declaration| declaration.name.as_str())
            .chain(
                import_schema
                    .constants
                    .iter()
                    .map(|constant| constant.name.as_str()),
            )
            .collect();

        Self {
            import,
            import_schema,
            import_additions: &import_version.additions,
            parser,
            import_names,
        }
    }

    pub(crate) fn apply(mut self) -> Result<(), DefinitionError> {
        for declaration in self.import_schema.tags() {
            match self.parser.schema().find_tag_declaration(&declaration.name) {
                Some(current)
                    if current.ty == declaration.ty
                        && current.places == declaration.places
                        && current.repeatable == declaration.repeatable
                        && current.is_const == declaration.is_const => {}
                Some(_) => return Err(self.create_collision_error(&declaration.name)),
                None => {
                    let declaration = TagDeclaration {
                        origin: Some(self.map_origin(declaration.origin.as_ref())),
                        ..declaration.clone()
                    };

                    self.parser.push_tag(declaration);
                }
            }
        }

        for constant in &self.import_schema.constants {
            let constant = self.map_constant(constant);

            if self.has_declaration(&constant.name, constant.origin.as_ref())? {
                continue;
            }

            self.parser.push_constant(constant);
        }

        for declaration in self.import_schema.types() {
            let declaration = self.map_declaration(declaration);

            if self.has_declaration(&declaration.name, declaration.origin.as_ref())? {
                continue;
            }

            self.parser.push_type(declaration);
        }

        Ok(())
    }

    /// A declaration of `name` from another origin is a collision error.
    fn has_declaration(
        &self,
        name: &str,
        origin: Option<&TypeOrigin>,
    ) -> Result<bool, DefinitionError> {
        let schema = self.parser.schema();
        let current_origin = schema
            .find_declaration(name)
            .map(|declaration| declaration.origin.as_ref())
            .or_else(|| {
                schema
                    .find_constant(name)
                    .map(|constant| constant.origin.as_ref())
            });

        match current_origin {
            None => Ok(false),
            Some(current_origin) if current_origin.is_some() && current_origin == origin => {
                Ok(true)
            }
            Some(_) => Err(self.create_collision_error(name)),
        }
    }

    fn create_collision_error(&self, name: &str) -> DefinitionError {
        DefinitionError::new(
            self.import.span,
            format!(
                "`use {} {};` declares `{name}`, which is already declared; import it with `as`",
                self.import.name, self.import.version
            ),
        )
    }

    fn map_origin(&self, origin: Option<&TypeOrigin>) -> TypeOrigin {
        origin.cloned().unwrap_or_else(|| self.import.origin())
    }

    fn map_name(&self, name: &str) -> String {
        if self.import_names.contains(name) {
            self.import.qualify(name)
        } else {
            name.to_owned()
        }
    }

    fn map_constant(&self, constant: &Constant) -> Constant {
        Constant {
            name: self.import.qualify(&constant.name),
            ty: self.map_type(&constant.ty),
            value: self.map_literal(&constant.value),
            origin: Some(self.map_origin(constant.origin.as_ref())),
            ..constant.clone()
        }
    }

    fn map_declaration(&mut self, declaration: &TypeDeclaration) -> TypeDeclaration {
        let kind = match &declaration.kind {
            TypeKind::Struct { parent, fields } => TypeKind::Struct {
                parent: parent.as_deref().map(|parent| self.map_name(parent)),
                fields: self.map_fields(fields),
            },
            TypeKind::Union(variants) => TypeKind::Union(
                variants
                    .iter()
                    .map(|variant| self.map_variant(variant))
                    .collect(),
            ),
            TypeKind::Enumeration(members) => TypeKind::Enumeration(
                members
                    .iter()
                    .map(|member| Member {
                        id: self.parser.allocate_member_id(),
                        origin_minor: Some(self.import_additions.resolve_member_minor(member)),
                        ..member.clone()
                    })
                    .collect(),
            ),
        };

        TypeDeclaration {
            name: self.import.qualify(&declaration.name),
            kind,
            overlay: declaration
                .overlay
                .as_deref()
                .map(|overlay| self.map_name(overlay)),
            origin: Some(self.map_origin(declaration.origin.as_ref())),
            ..declaration.clone()
        }
    }

    fn map_variant(&mut self, variant: &Variant) -> Variant {
        let payload = match &variant.payload {
            Payload::Unit => Payload::Unit,
            Payload::Value(ty) => Payload::Value(self.map_type(ty)),
            Payload::Fields(fields) => Payload::Fields(self.map_fields(fields)),
        };

        Variant {
            id: self.parser.allocate_variant_id(),
            payload,
            origin_minor: Some(self.import_additions.resolve_variant_minor(variant)),
            ..variant.clone()
        }
    }

    fn map_fields(&mut self, fields: &[Field]) -> Vec<Field> {
        fields
            .iter()
            .map(|field| Field {
                id: self.parser.allocate_field_id(),
                origin_minor: Some(self.import_additions.resolve_field_minor(field)),
                ty: self.map_type(&field.ty),
                default: field
                    .default
                    .as_ref()
                    .map(|default| self.map_literal(default)),
                ..field.clone()
            })
            .collect()
    }

    fn map_type(&self, ty: &TypeRef) -> TypeRef {
        match ty {
            TypeRef::Declaration(name) => TypeRef::Declaration(self.map_name(name)),
            TypeRef::List(item, length) => TypeRef::List(Box::new(self.map_type(item)), *length),
            TypeRef::Record { key, value, length } => TypeRef::Record {
                key: Box::new(self.map_type(key)),
                value: Box::new(self.map_type(value)),
                length: *length,
            },
            TypeRef::Nullable(inner) => TypeRef::Nullable(Box::new(self.map_type(inner))),
            ty => ty.clone(),
        }
    }

    /// Member names resolve through their type and are not qualified.
    fn map_literal(&self, literal: &Literal) -> Literal {
        match literal {
            Literal::Name(name) => Literal::Name(self.map_name(name)),
            Literal::List(items) => {
                Literal::List(items.iter().map(|item| self.map_literal(item)).collect())
            }
            Literal::Map(entries) => Literal::Map(
                entries
                    .iter()
                    .map(|(key, value)| (self.map_literal(key), self.map_literal(value)))
                    .collect(),
            ),
            literal => literal.clone(),
        }
    }
}
