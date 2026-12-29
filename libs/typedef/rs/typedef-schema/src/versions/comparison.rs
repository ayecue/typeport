use std::collections::{HashMap, HashSet};

use super::AdditionTable;
use crate::error::DefinitionError;
use crate::model::{Field, Member, Payload, Schema, Span, TypeKind, TypeRef, Variant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComparisonMode {
    /// Fields, variants and members may be appended.
    Append,
    /// No field, variant or member may be added.
    Exact,
}

/// A minor may only append optional or defaulted items and may not rename them, since the JSON codec writes names.
pub struct TypeComparison<'a> {
    older: &'a Schema,
    old_indices: HashMap<&'a str, usize>,
    old_additions: &'a AdditionTable,
    newer: &'a Schema,
    new_indices: HashMap<&'a str, usize>,
    minor: u16,
    exact_description: &'static str,
    pairs: HashMap<usize, usize>,
    compared_types: HashSet<(usize, ComparisonMode)>,
    additions: AdditionTable,
}

impl<'a> TypeComparison<'a> {
    #[must_use]
    pub fn new(
        older: &'a Schema,
        old_additions: &'a AdditionTable,
        newer: &'a Schema,
        minor: u16,
    ) -> Self {
        Self {
            older,
            old_indices: Self::declaration_indices(older),
            old_additions,
            newer,
            new_indices: Self::declaration_indices(newer),
            minor,
            exact_description: "a type with a fixed layout",
            pairs: HashMap::new(),
            compared_types: HashSet::new(),
            additions: AdditionTable::default(),
        }
    }

    #[must_use]
    pub fn with_exact_description(mut self, description: &'static str) -> Self {
        self.exact_description = description;

        self
    }

    #[must_use]
    pub fn minor(&self) -> u16 {
        self.minor
    }

    #[must_use]
    pub fn into_additions(self) -> AdditionTable {
        self.additions
    }

    /// Imports must stay on the previous minor's major and may not move to an older minor.
    pub fn compare_imports(&mut self) -> Result<(), DefinitionError> {
        let older_origins = self.older.resolve_origins();

        for (name, version) in self.newer.resolve_origins() {
            self.additions.set_import_minor(
                name,
                self.old_additions.find_import_minors(name),
                older_origins.get(name).map(|version| version.minor),
                self.minor,
                version.minor,
            );
        }

        for import in self.newer.imports() {
            let Some(old) = self
                .older
                .imports()
                .iter()
                .find(|old| old.name == import.name)
            else {
                continue;
            };

            if import.version.major != old.version.major || import.version.minor < old.version.minor
            {
                return Err(DefinitionError::new(
                    import.span(),
                    format!(
                        "imports `{} {}` where the previous minor imports {}; a minor may only import a newer minor of the same major",
                        import.name, import.version, old.version
                    ),
                ));
            }
        }

        Ok(())
    }

    pub fn compare_by_name(&mut self, removal_check: bool) -> Result<(), DefinitionError> {
        let (older, newer) = (self.older, self.newer);
        let matched_old_indices: HashSet<usize> = self.pairs.values().copied().collect();

        for (new_index, declaration) in newer.types().iter().enumerate() {
            if self.pairs.contains_key(&new_index) {
                continue;
            }

            let Some(&old_index) = self.old_indices.get(declaration.name.as_str()) else {
                continue;
            };

            if matched_old_indices.contains(&old_index) {
                continue;
            }

            self.compare_type(old_index, new_index, ComparisonMode::Append)?;
        }

        if removal_check
            && let Some(removed_type) = older
                .types()
                .iter()
                .find(|old| !self.new_indices.contains_key(old.name.as_str()))
        {
            return Err(DefinitionError::new(
                Span::default(),
                format!("removes the type `{}`", removed_type.name),
            ));
        }

        Ok(())
    }

    pub fn compare_types(
        &mut self,
        old: &TypeRef,
        new: &TypeRef,
        mode: ComparisonMode,
        span: Span,
        subject: &str,
    ) -> Result<(), DefinitionError> {
        match (old, new) {
            (TypeRef::Bool, TypeRef::Bool) | (TypeRef::Char, TypeRef::Char) => Ok(()),
            (TypeRef::Bytes(old_len), TypeRef::Bytes(new_len)) => {
                if old_len != new_len {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes the length requirement of {subject}"),
                    ));
                }

                Ok(())
            }
            (TypeRef::String(old, old_req), TypeRef::String(new, new_req)) if old == new => {
                if old_req != new_req {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes the requirements of {subject}"),
                    ));
                }

                Ok(())
            }
            (TypeRef::Number(old, old_bounds), TypeRef::Number(new, new_bounds)) if old == new => {
                if crate::Schema::resolve_bounds(*old, old_bounds).ok()
                    != crate::Schema::resolve_bounds(*new, new_bounds).ok()
                {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes the range requirement of {subject}"),
                    ));
                }

                Ok(())
            }
            (TypeRef::List(old, old_len), TypeRef::List(new, new_len)) => {
                if old_len != new_len {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes the length requirement of {subject}"),
                    ));
                }

                self.compare_types(old, new, mode, span, subject)
            }
            (TypeRef::Nullable(old), TypeRef::Nullable(new)) => {
                self.compare_types(old, new, mode, span, subject)
            }
            (
                TypeRef::Record {
                    key: old_key,
                    value: old,
                    length: old_len,
                },
                TypeRef::Record {
                    key: new_key,
                    value: new,
                    length: new_len,
                },
            ) => {
                if old_len != new_len {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes the length requirement of {subject}"),
                    ));
                }

                self.compare_types(old_key, new_key, mode, span, subject)?;

                self.compare_types(old, new, mode, span, subject)
            }
            (TypeRef::Declaration(old), TypeRef::Declaration(new)) => {
                match (
                    self.old_indices.get(old.as_str()),
                    self.new_indices.get(new.as_str()),
                ) {
                    (Some(&old), Some(&new)) => self.compare_type(old, new, mode),
                    _ => Err(DefinitionError::new(span, format!("changes {subject}"))),
                }
            }
            _ => Err(DefinitionError::new(
                span,
                format!("changes the type of {subject}"),
            )),
        }
    }

    fn compare_type(
        &mut self,
        old_index: usize,
        new_index: usize,
        mode: ComparisonMode,
    ) -> Result<(), DefinitionError> {
        let (older, newer) = (self.older, self.newer);
        let old = &older.types()[old_index];
        let new = &newer.types()[new_index];

        match self.pairs.get(&new_index) {
            Some(&matched_old_index) if matched_old_index != old_index => {
                return Err(DefinitionError::new(
                    new.span(),
                    format!(
                        "`{}` replaces both `{}` and `{}`",
                        new.name,
                        older.types()[matched_old_index].name,
                        old.name
                    ),
                ));
            }
            _ => {}
        }

        if old.name != new.name {
            return Err(DefinitionError::new(
                new.span(),
                format!("renames the type `{}` to `{}`", old.name, new.name),
            ));
        }

        self.pairs.insert(new_index, old_index);
        if !self.compared_types.insert((new_index, mode)) {
            return Ok(());
        }

        match (&old.kind, &new.kind) {
            (
                TypeKind::Struct {
                    parent: old_parent,
                    fields: old_fields,
                },
                TypeKind::Struct {
                    parent: new_parent,
                    fields: new_fields,
                },
            ) => {
                match (old_parent, new_parent) {
                    (None, None) => {}
                    (Some(old_parent), Some(new_parent)) => self.compare_types(
                        &TypeRef::Declaration(old_parent.clone()),
                        &TypeRef::Declaration(new_parent.clone()),
                        mode,
                        new.span(),
                        &format!("the struct `{}` extends", new.name),
                    )?,
                    _ => {
                        return Err(DefinitionError::new(
                            new.span(),
                            format!("changes whether `{}` extends a struct", new.name),
                        ));
                    }
                }

                self.compare_fields(old_fields, new_fields, mode, new.span())
            }
            (TypeKind::Union(old_variants), TypeKind::Union(new_variants)) => {
                self.compare_variants(old_variants, new_variants, mode, new.span())
            }
            (TypeKind::Enumeration(old_members), TypeKind::Enumeration(new_members)) => {
                self.compare_members(old_members, new_members, mode, new.span())
            }
            _ => Err(DefinitionError::new(
                new.span(),
                format!(
                    "changes whether `{}` is a struct, a union or an enumeration",
                    new.name
                ),
            )),
        }
    }

    pub fn compare_fields(
        &mut self,
        old: &[Field],
        new: &[Field],
        mode: ComparisonMode,
        span: Span,
    ) -> Result<(), DefinitionError> {
        if let Some(removed_field) = old.get(new.len()) {
            return Err(DefinitionError::new(
                span,
                format!("removes the field `{}`", removed_field.name),
            ));
        }

        for (old_field, new_field) in old.iter().zip(new) {
            if old_field.name != new_field.name {
                return Err(DefinitionError::new(
                    new_field.span(),
                    format!(
                        "renames the field `{}` to `{}`",
                        old_field.name, new_field.name
                    ),
                ));
            }

            if old_field.optional != new_field.optional {
                return Err(DefinitionError::new(
                    new_field.span(),
                    format!("changes whether `{}` is optional", new_field.name),
                ));
            }

            if old_field.flatten != new_field.flatten {
                return Err(DefinitionError::new(
                    new_field.span(),
                    format!("changes whether `{}` is flattened", new_field.name),
                ));
            }

            let subject = format!("`{}`", new_field.name);

            self.compare_types(
                &old_field.ty,
                &new_field.ty,
                mode,
                new_field.span(),
                &subject,
            )?;
            if self.older.resolve_default(old_field) != self.newer.resolve_default(new_field) {
                return Err(DefinitionError::new(
                    new_field.span(),
                    format!("changes the default of `{}`", new_field.name),
                ));
            }

            let addition_minor = self.old_additions.resolve_field_minor(old_field);

            self.additions.set_field(new_field.id, addition_minor);
        }

        for added_field in new.iter().skip(old.len()) {
            if mode == ComparisonMode::Exact {
                return Err(self.reject_addition(added_field.span(), &added_field.name));
            }

            if !(added_field.optional
                || added_field.default.is_some()
                || added_field.fill.is_some())
                || added_field.flatten
            {
                return Err(DefinitionError::new(
                    added_field.span(),
                    format!(
                        "adds the field `{}` without making it optional, giving it a default or filling it; a minor version may only add fields that older peers can omit",
                        added_field.name
                    ),
                ));
            }

            self.additions.set_field(added_field.id, self.minor);
        }

        Ok(())
    }

    fn compare_variants(
        &mut self,
        old: &[Variant],
        new: &[Variant],
        mode: ComparisonMode,
        span: Span,
    ) -> Result<(), DefinitionError> {
        if let Some(removed_variant) = old.get(new.len()) {
            return Err(DefinitionError::new(
                span,
                format!("removes the variant `{}`", removed_variant.name),
            ));
        }

        for (old_variant, new_variant) in old.iter().zip(new) {
            let span = new_variant.span();

            if old_variant.name != new_variant.name {
                return Err(DefinitionError::new(
                    span,
                    format!(
                        "renames the variant `{}` to `{}`",
                        old_variant.name, new_variant.name
                    ),
                ));
            }

            match (&old_variant.payload, &new_variant.payload) {
                (Payload::Unit, Payload::Unit) => {}
                (Payload::Value(old_value), Payload::Value(new_value)) => {
                    let subject = format!("`{}`", new_variant.name);

                    self.compare_types(old_value, new_value, mode, span, &subject)?;
                }
                (Payload::Fields(old_fields), Payload::Fields(new_fields)) => {
                    self.compare_fields(old_fields, new_fields, mode, span)?;
                }
                _ => {
                    return Err(DefinitionError::new(
                        span,
                        format!("changes the payload of `{}`", new_variant.name),
                    ));
                }
            }

            let addition_minor = self.old_additions.resolve_variant_minor(old_variant);

            self.additions.set_variant(new_variant.id, addition_minor);
        }

        for added_variant in new.iter().skip(old.len()) {
            if mode == ComparisonMode::Exact {
                return Err(self.reject_addition(added_variant.span(), &added_variant.name));
            }

            self.additions.set_variant(added_variant.id, self.minor);
        }

        Ok(())
    }

    fn compare_members(
        &mut self,
        old: &[Member],
        new: &[Member],
        mode: ComparisonMode,
        span: Span,
    ) -> Result<(), DefinitionError> {
        if let Some(removed_member) = old.get(new.len()) {
            return Err(DefinitionError::new(
                span,
                format!("removes the member `{}`", removed_member.name),
            ));
        }

        for (index, (old_member, new_member)) in (0..).zip(old.iter().zip(new)) {
            if old_member.name != new_member.name {
                return Err(DefinitionError::new(
                    new_member.span(),
                    format!(
                        "renames the member `{}` to `{}`",
                        old_member.name, new_member.name
                    ),
                ));
            }

            if old_member.value.unwrap_or(index) != new_member.value.unwrap_or(index) {
                return Err(DefinitionError::new(
                    new_member.span(),
                    format!("changes the value of `{}`", new_member.name),
                ));
            }

            let addition_minor = self.old_additions.resolve_member_minor(old_member);

            self.additions.set_member(new_member.id, addition_minor);
        }

        for added_member in new.iter().skip(old.len()) {
            if mode == ComparisonMode::Exact {
                return Err(self.reject_addition(added_member.span(), &added_member.name));
            }

            self.additions.set_member(added_member.id, self.minor);
        }

        Ok(())
    }

    fn reject_addition(&self, span: Span, name: &str) -> DefinitionError {
        DefinitionError::new(span, format!("adds `{name}` to {}", self.exact_description))
    }

    fn declaration_indices(schema: &Schema) -> HashMap<&str, usize> {
        let mut indices = HashMap::with_capacity(schema.types().len());

        for (index, declaration) in schema.types().iter().enumerate() {
            indices.entry(declaration.name.as_str()).or_insert(index);
        }

        indices
    }
}
