use std::collections::BTreeSet;

use super::{
    DocumentationRef, Field, OVERLAY_TAG, Payload, Schema, TagList, TypeDeclaration, TypeKind,
    TypeRef,
};

pub const OVERLAY_SUFFIX: &str = "Overlay";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverlayChange<'s> {
    Replace,
    /// Replaces the entries of the same keys and adds the others.
    MergeEntries,
    /// Applies to the field's value, or to the struct's defaults when the field has none.
    Apply(&'s TypeDeclaration),
}

impl Schema {
    /// Also the structs of their struct fields, recursively; not imported ones, whose schema declares their overlays.
    #[must_use]
    pub fn resolve_overlay_targets(&self) -> Vec<&TypeDeclaration> {
        let mut names = BTreeSet::new();

        for declaration in self
            .types
            .iter()
            .filter(|declaration| declaration.origin.is_none() && declaration.tags.has(OVERLAY_TAG))
        {
            self.add_overlay_target(declaration, &mut names);
        }

        for field in self
            .list_own_fields()
            .filter(|field| field.tags.has(OVERLAY_TAG))
        {
            if let Some(declaration) = self.resolve_struct(&field.ty) {
                self.add_overlay_target(declaration, &mut names);
            }
        }

        self.types
            .iter()
            .filter(|declaration| {
                declaration.origin.is_none() && names.contains(declaration.name.as_str())
            })
            .collect()
    }

    #[must_use]
    pub fn resolve_struct(&self, ty: &TypeRef) -> Option<&TypeDeclaration> {
        match ty.non_null() {
            TypeRef::Declaration(name) => self
                .find_declaration(name)
                .filter(|declaration| matches!(declaration.kind, TypeKind::Struct { .. })),
            _ => None,
        }
    }

    #[must_use]
    pub fn resolve_overlay_change(&self, field: &Field) -> OverlayChange<'_> {
        if let Some(declaration) = self.resolve_struct(&field.ty) {
            return OverlayChange::Apply(declaration);
        }

        match &field.ty {
            TypeRef::Record { .. } if !field.optional => OverlayChange::MergeEntries,
            _ => OverlayChange::Replace,
        }
    }

    #[must_use]
    pub fn find_overlay(&self, declaration: &TypeDeclaration) -> Option<&TypeDeclaration> {
        self.types
            .iter()
            .find(|other| other.overlay.as_deref() == Some(declaration.name.as_str()))
    }

    pub(crate) fn add_overlays(&mut self) {
        let overlay_targets = self.resolve_overlay_targets();
        let overlay_target_names: BTreeSet<String> = overlay_targets
            .iter()
            .map(|declaration| declaration.name.clone())
            .collect();
        let overlays: Vec<TypeDeclaration> = overlay_targets
            .into_iter()
            .map(|declaration| self.create_overlay(declaration, &overlay_target_names))
            .collect();

        for declaration in self
            .types
            .iter_mut()
            .filter(|declaration| declaration.origin.is_none())
        {
            let fields: Vec<&mut Field> = match &mut declaration.kind {
                TypeKind::Struct { fields, .. } => fields.iter_mut().collect(),
                TypeKind::Union(variants) => variants
                    .iter_mut()
                    .flat_map(|variant| match &mut variant.payload {
                        Payload::Fields(fields) => fields.iter_mut().collect(),
                        _ => Vec::new(),
                    })
                    .collect(),
                TypeKind::Enumeration(_) => Vec::new(),
            };

            for field in fields
                .into_iter()
                .filter(|field| field.tags.has(OVERLAY_TAG))
            {
                field.ty = Self::map_overlay_type(&field.ty, &overlay_target_names);
            }
        }

        for overlay in overlays {
            self.push_type(overlay);
        }
    }

    fn add_overlay_target<'s>(
        &'s self,
        declaration: &'s TypeDeclaration,
        names: &mut BTreeSet<&'s str>,
    ) {
        if !names.insert(&declaration.name) {
            return;
        }

        for field in self.resolve_struct_fields(declaration) {
            if let Some(inner) = self.resolve_struct(&field.ty) {
                self.add_overlay_target(inner, names);
            }
        }
    }

    /// Overlay fields are optional without a default, except `flatten` fields; a struct field's type is its struct's
    /// overlay.
    fn create_overlay(
        &self,
        declaration: &TypeDeclaration,
        overlay_target_names: &BTreeSet<String>,
    ) -> TypeDeclaration {
        let fields = self
            .resolve_struct_fields(declaration)
            .into_iter()
            .enumerate()
            .map(|(index, field)| Field {
                order: u32::try_from(index).expect("field order fits u32"),
                optional: !field.flatten,
                ty: Self::map_overlay_type(&field.ty, overlay_target_names),
                default: None,
                fill: None,
                ..field.clone()
            })
            .collect();

        TypeDeclaration {
            docs: DocumentationRef::default(),
            tags: TagList::default(),
            name: format!("{}{OVERLAY_SUFFIX}", declaration.name),
            previous_name: declaration
                .previous_name
                .as_ref()
                .map(|name| format!("{name}{OVERLAY_SUFFIX}")),
            kind: TypeKind::Struct {
                parent: None,
                fields,
            },
            overlay: Some(declaration.name.clone()),
            origin: None,
            span: declaration.span,
        }
    }

    #[must_use]
    pub fn resolve_overlay_target_type(&self, ty: &TypeRef) -> TypeRef {
        match ty {
            TypeRef::Declaration(name) => match self
                .find_declaration(name)
                .and_then(|declaration| declaration.overlay.as_ref())
            {
                Some(target) => TypeRef::Declaration(target.clone()),
                None => ty.clone(),
            },
            TypeRef::Nullable(inner) => {
                TypeRef::Nullable(Box::new(self.resolve_overlay_target_type(inner)))
            }
            ty => ty.clone(),
        }
    }

    fn map_overlay_type(ty: &TypeRef, overlay_target_names: &BTreeSet<String>) -> TypeRef {
        match ty {
            TypeRef::Declaration(name) if overlay_target_names.contains(name) => {
                TypeRef::Declaration(format!("{name}{OVERLAY_SUFFIX}"))
            }
            TypeRef::Nullable(inner) => TypeRef::Nullable(Box::new(Self::map_overlay_type(
                inner,
                overlay_target_names,
            ))),
            ty => ty.clone(),
        }
    }
}
