use std::collections::HashMap;

use typedef_schema::{Field, Payload, Schema, TypeDeclaration, TypeKind, TypeShape};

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

    fn resolve_shape<'s>(shape: &TypeShape<'s>, resolve: &mut impl FnMut(&'s str) -> Self) -> Self {
        match shape {
            TypeShape::Bool | TypeShape::Char => Self::ALL,
            TypeShape::Number(kind, _) => Self {
                copy: true,
                eq: !kind.is_float(),
            },
            TypeShape::String(..) | TypeShape::Bytes(_) => Self::ALL.without_copy(),
            TypeShape::List(item, _) | TypeShape::Record { value: item, .. } => {
                Self::resolve_shape(item, resolve).without_copy()
            }
            TypeShape::Nullable(inner) => Self::resolve_shape(inner, resolve),
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                resolve(name)
            }
        }
    }

    fn resolve_fields<'s>(
        schema: &'s Schema,
        fields: impl IntoIterator<Item = &'s Field>,
        resolve: &mut impl FnMut(&'s str) -> Self,
    ) -> Self {
        fields.into_iter().fold(Self::ALL, |derives, field| {
            derives.intersect(Self::resolve_shape(
                &schema.resolve_shape(&field.ty),
                resolve,
            ))
        })
    }

    fn resolve_type<'s>(
        schema: &'s Schema,
        declaration: &'s TypeDeclaration,
        resolve: &mut impl FnMut(&'s str) -> Self,
    ) -> Self {
        match &declaration.kind {
            TypeKind::Struct { .. } => {
                Self::resolve_fields(schema, schema.resolve_struct_fields(declaration), resolve)
            }
            TypeKind::Union(variants) => variants.iter().fold(Self::ALL, |derives, variant| {
                derives.intersect(match &variant.payload {
                    Payload::Unit => Self::ALL,
                    Payload::Value(ty) => Self::resolve_shape(&schema.resolve_shape(ty), resolve),
                    Payload::Fields(fields) => Self::resolve_fields(schema, fields, resolve),
                })
            }),
            TypeKind::Enumeration(_) => Self::ALL,
        }
    }

    /// Propagate local restrictions through recursive groups until each
    /// declaration supports only derives its dependencies also support.
    fn analyze(schema: &Schema) -> HashMap<&str, Self> {
        let mut dependents = HashMap::<&str, Vec<&str>>::new();
        let mut derives = HashMap::with_capacity(schema.types().len());
        let mut worklist = Vec::new();

        for declaration in schema.types() {
            let name = declaration.name.as_str();
            let local = Self::resolve_type(schema, declaration, &mut |target| {
                dependents.entry(target).or_default().push(name);

                Self::ALL
            });

            derives.insert(name, local);
            if local != Self::ALL {
                worklist.push(name);
            }
        }

        worklist.extend(
            dependents
                .keys()
                .copied()
                .filter(|name| !derives.contains_key(name)),
        );
        while let Some(name) = worklist.pop() {
            let limit = derives.get(name).copied().unwrap_or(Self::NONE);

            for &dependent in dependents.get(name).into_iter().flatten() {
                let current = derives.get_mut(dependent).unwrap();
                let intersection = current.intersect(limit);

                if *current != intersection {
                    *current = intersection;
                    worklist.push(dependent);
                }
            }
        }

        derives
    }
}

impl RustTypeMapper<'_> {
    #[must_use]
    pub fn resolve_derives(&self, shape: &TypeShape<'_>) -> DeriveSet {
        DeriveSet::resolve_shape(shape, &mut |name| self.resolve_declaration_derives(name))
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
        DeriveSet::resolve_type(self.schema, declaration, &mut |name| {
            self.resolve_declaration_derives(name)
        })
    }

    fn resolve_declaration_derives(&self, name: &str) -> DeriveSet {
        self.derives
            .get_or_init(|| DeriveSet::analyze(self.schema))
            .get(name)
            .copied()
            .unwrap_or(DeriveSet::NONE)
    }
}
