use std::collections::{HashMap, HashSet};

use typecast_binary_layout::{FieldsPlan, PayloadPlan, TypeContent};
use typedef_schema::TypeShape;

use super::BinaryTypeMapper;

impl<'a> BinaryTypeMapper<'a> {
    /// Fields of a local `flatten` don't count: their struct owns its values.
    pub fn has_borrowed_fields(fields: &FieldsPlan<'_>) -> bool {
        fields.fields().any(|field| {
            field.flatten_path.is_empty()
                && matches!(
                    field.ty.non_null(),
                    TypeShape::String(..) | TypeShape::List(..)
                )
        })
    }

    pub fn is_plain(&self, ty: &TypeShape<'_>) -> bool {
        Self::check_shape(ty, &mut |name| self.is_plain_declaration(name))
    }

    pub fn is_plain_body(&self, fields: &FieldsPlan<'_>) -> bool {
        fields.fields().all(|field| self.is_plain(&field.ty))
    }

    pub fn is_plain_content(&self, content: &TypeContent<'_>) -> bool {
        Self::check_content(content, &mut |name| self.is_plain_declaration(name))
    }

    fn check_shape<'s>(ty: &TypeShape<'s>, check: &mut impl FnMut(&'s str) -> bool) -> bool {
        match ty {
            TypeShape::Bool | TypeShape::Char | TypeShape::Number(..) => true,
            TypeShape::String(..) | TypeShape::Bytes(_) | TypeShape::Record { .. } => false,
            TypeShape::List(inner, _) | TypeShape::Nullable(inner) => {
                Self::check_shape(inner, check)
            }
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                check(name)
            }
        }
    }

    fn check_content<'s>(
        content: &TypeContent<'s>,
        check: &mut impl FnMut(&'s str) -> bool,
    ) -> bool {
        match content {
            TypeContent::Struct(fields) => fields
                .fields()
                .all(|field| Self::check_shape(&field.ty, check)),
            TypeContent::Union(union_plan) => {
                union_plan
                    .variants
                    .iter()
                    .all(|variant| match &variant.payload {
                        PayloadPlan::Unit => true,
                        PayloadPlan::Value(ty) => Self::check_shape(ty, check),
                        PayloadPlan::Fields(fields) => fields
                            .fields()
                            .all(|field| Self::check_shape(&field.ty, check)),
                    })
            }
            TypeContent::Enumeration(_) => true,
        }
    }

    fn is_plain_declaration(&self, name: &str) -> bool {
        self.plain_types
            .get_or_init(|| self.collect_plain_types())
            .contains(name)
    }

    /// A recursive group stays plain only if all of its reachable fields are plain.
    fn collect_plain_types(&self) -> HashSet<&'a str> {
        let mut dependents = HashMap::<&str, Vec<&str>>::new();
        let mut plain = HashSet::new();

        for plan in self.layout.types() {
            let name = plan.name();

            if Self::check_content(&plan.content, &mut |target| {
                dependents.entry(target).or_default().push(name);

                true
            }) {
                plain.insert(name);
            }
        }

        let mut worklist: Vec<_> = dependents
            .keys()
            .copied()
            .filter(|name| !plain.contains(name))
            .collect();

        while let Some(name) = worklist.pop() {
            for dependent in dependents.remove(name).into_iter().flatten() {
                if plain.remove(dependent) {
                    worklist.push(dependent);
                }
            }
        }

        plain
    }
}
