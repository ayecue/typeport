use typedef_schema::{Field, Payload, TypeDeclaration, TypeKind, TypeShape};

use super::RustTypeMapper;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeriveSet {
    pub copy: bool,
    pub eq: bool,
}

impl DeriveSet {
    pub const ALL: Self = Self {
        copy: true,
        eq: true,
    };
    pub const NONE: Self = Self {
        copy: false,
        eq: false,
    };

    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        Self {
            copy: self.copy && other.copy,
            eq: self.eq && other.eq,
        }
    }

    #[must_use]
    pub fn without_copy(self) -> Self {
        Self {
            copy: false,
            ..self
        }
    }
}

impl<'s> RustTypeMapper<'s> {
    #[must_use]
    pub fn resolve_derives(&self, shape: &TypeShape<'_>) -> DeriveSet {
        match shape {
            TypeShape::Bool | TypeShape::Char => DeriveSet::ALL,
            TypeShape::Number(kind, _) => DeriveSet {
                copy: true,
                eq: !kind.is_float(),
            },
            TypeShape::String(..) | TypeShape::Bytes(_) => DeriveSet::ALL.without_copy(),
            TypeShape::List(item, _) => self.resolve_derives(item).without_copy(),
            TypeShape::Record { value, .. } => self.resolve_derives(value).without_copy(),
            TypeShape::Nullable(inner) => self.resolve_derives(inner),
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                self.resolve_declaration_derives(name)
            }
        }
    }

    #[must_use]
    pub fn resolve_field_derives<'f>(
        &self,
        fields: impl IntoIterator<Item = &'f Field>,
    ) -> DeriveSet {
        fields.into_iter().fold(DeriveSet::ALL, |derives, field| {
            derives.intersect(self.resolve_derives(&self.schema.resolve_shape(&field.ty)))
        })
    }

    #[must_use]
    pub fn resolve_type_derives(&self, declaration: &TypeDeclaration) -> DeriveSet {
        match &declaration.kind {
            TypeKind::Struct { .. } => {
                self.resolve_field_derives(self.schema.resolve_struct_fields(declaration))
            }
            TypeKind::Union(variants) => {
                variants.iter().fold(DeriveSet::ALL, |derives, variant| {
                    derives.intersect(match &variant.payload {
                        Payload::Unit => DeriveSet::ALL,
                        Payload::Value(ty) => self.resolve_derives(&self.schema.resolve_shape(ty)),
                        Payload::Fields(fields) => self.resolve_field_derives(fields),
                    })
                })
            }
            TypeKind::Enumeration(_) => DeriveSet::ALL,
        }
    }

    /// Where a declaration recurs inside itself, it derives what its other contents derive.
    fn resolve_declaration_derives(&self, name: &str) -> DeriveSet {
        let Some(declaration) = self.schema.find_declaration(name) else {
            return DeriveSet::NONE;
        };

        if !self.path_names.borrow_mut().insert(&declaration.name) {
            return DeriveSet::ALL;
        }

        let derives = self.resolve_type_derives(declaration);

        self.path_names
            .borrow_mut()
            .remove(declaration.name.as_str());

        derives
    }
}
