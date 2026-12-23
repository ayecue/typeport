use std::collections::BTreeSet;

use super::{Payload, Schema, TypeKind, TypeRef, TypeShape};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementTable<'s> {
    types: BTreeSet<&'s str>,
    patterns: Vec<&'s str>,
}

impl<'s> RequirementTable<'s> {
    #[must_use]
    pub fn new(schema: &'s Schema) -> Self {
        let mut table = Self {
            types: BTreeSet::new(),
            patterns: Vec::new(),
        };

        for declaration in schema.types() {
            for ty in Self::collect_contents(&declaration.kind) {
                table.add_patterns_of(ty);
            }
        }

        loop {
            let previous_type_count = table.types.len();

            for declaration in schema.types() {
                let is_parent_required = schema
                    .find_parent(declaration)
                    .is_some_and(|parent| table.types.contains(parent.name.as_str()));

                if is_parent_required
                    || Self::collect_contents(&declaration.kind).any(|ty| table.requires_type(ty))
                {
                    table.types.insert(declaration.name.as_str());
                }
            }

            if table.types.len() == previous_type_count {
                return table;
            }
        }
    }

    /// For a type outside the schema's declarations, such as a message field's.
    pub fn add_patterns_of(&mut self, ty: &'s TypeRef) {
        match ty {
            TypeRef::String(_, requirements) => {
                if let Some(pattern) = &requirements.pattern
                    && !self.patterns.contains(&pattern.as_str())
                {
                    self.patterns.push(pattern);
                }
            }
            TypeRef::List(item, _) | TypeRef::Nullable(item) => self.add_patterns_of(item),
            TypeRef::Record { key, value, .. } => {
                self.add_patterns_of(key);
                self.add_patterns_of(value);
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn requires(&self, shape: &TypeShape<'_>) -> bool {
        match shape {
            TypeShape::Struct(name) | TypeShape::Union(name) => self.types.contains(name),
            TypeShape::List(item, _) | TypeShape::Nullable(item) if self.requires(item) => true,
            TypeShape::Record { key, value, .. } if self.requires(key) || self.requires(value) => {
                true
            }
            shape => shape.has_requirements(),
        }
    }

    #[must_use]
    pub fn patterns(&self) -> &[&'s str] {
        &self.patterns
    }

    #[must_use]
    pub fn find_pattern_index(&self, pattern: &str) -> Option<usize> {
        self.patterns.iter().position(|source| *source == pattern)
    }

    fn requires_type(&self, ty: &TypeRef) -> bool {
        match ty {
            TypeRef::Declaration(name) => self.types.contains(name.as_str()),
            TypeRef::List(item, _) | TypeRef::Nullable(item) if self.requires_type(item) => true,
            TypeRef::Record { key, value, .. }
                if self.requires_type(key) || self.requires_type(value) =>
            {
                true
            }
            ty => ty.has_requirements(),
        }
    }

    fn collect_contents(kind: &TypeKind) -> impl Iterator<Item = &TypeRef> {
        let types: Vec<&TypeRef> = match kind {
            TypeKind::Struct { fields, .. } => fields.iter().map(|field| &field.ty).collect(),
            TypeKind::Union(variants) => variants
                .iter()
                .flat_map(|variant| match &variant.payload {
                    Payload::Unit => Vec::new(),
                    Payload::Value(ty) => vec![ty],
                    Payload::Fields(fields) => fields.iter().map(|field| &field.ty).collect(),
                })
                .collect(),
            TypeKind::Enumeration(_) => Vec::new(),
        };

        types.into_iter()
    }
}
