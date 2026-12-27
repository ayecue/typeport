use std::collections::{BTreeSet, HashMap};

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

        let mut dependents = HashMap::<&str, Vec<&str>>::new();
        let mut worklist = Vec::new();

        for declaration in schema.types() {
            let name = declaration.name.as_str();

            if let TypeKind::Struct {
                parent: Some(parent),
                ..
            } = &declaration.kind
            {
                dependents.entry(parent).or_default().push(name);
            }

            for ty in Self::collect_contents(&declaration.kind) {
                table.add_patterns_of(ty);

                if ty.has_requirements() {
                    if table.types.insert(name) {
                        worklist.push(name);
                    }
                } else {
                    Self::record_dependencies(ty, name, &mut dependents);
                }
            }
        }

        // Pattern indices follow source order. Only validation requirements propagate.
        while let Some(name) = worklist.pop() {
            for dependent in dependents.remove(name).into_iter().flatten() {
                if table.types.insert(dependent) {
                    worklist.push(dependent);
                }
            }
        }

        table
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

    fn record_dependencies(
        ty: &'s TypeRef,
        name: &'s str,
        dependents: &mut HashMap<&'s str, Vec<&'s str>>,
    ) {
        match ty {
            TypeRef::Declaration(target) => dependents.entry(target).or_default().push(name),
            TypeRef::List(item, _) | TypeRef::Nullable(item) => {
                Self::record_dependencies(item, name, dependents);
            }
            TypeRef::Record { key, value, .. } => {
                Self::record_dependencies(key, name, dependents);
                Self::record_dependencies(value, name, dependents);
            }
            _ => {}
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
