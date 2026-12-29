use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use super::{
    Constant, Field, Import, Payload, Tag, TagDeclaration, TypeDeclaration, TypeKind, TypeOrigin,
    TypeRef, TypeShape, Value,
};
use crate::check::SchemaCheck;
use crate::error::DefinitionError;
use crate::imports::{ImportResolver, NoImportResolver};
use crate::syntax::SchemaParser;
use crate::version::Version;

#[derive(Debug, Default)]
pub struct Schema {
    pub(crate) types: Vec<TypeDeclaration>,
    pub(crate) constants: Vec<Constant>,
    pub(crate) tags: Vec<TagDeclaration>,
    pub(crate) imports: Vec<Import>,
    pub(crate) uses_typedef: bool,
    type_index: OnceLock<HashMap<String, usize>>,
}

impl Clone for Schema {
    fn clone(&self) -> Self {
        Self {
            types: self.types.clone(),
            constants: self.constants.clone(),
            tags: self.tags.clone(),
            imports: self.imports.clone(),
            uses_typedef: self.uses_typedef,
            type_index: OnceLock::new(),
        }
    }
}

impl PartialEq for Schema {
    fn eq(&self, other: &Self) -> bool {
        self.types == other.types
            && self.constants == other.constants
            && self.tags == other.tags
            && self.imports == other.imports
            && self.uses_typedef == other.uses_typedef
    }
}

impl Schema {
    #[must_use]
    pub fn uses_utf16_le(&self) -> bool {
        let fields_use_utf16 =
            |fields: &[Field]| fields.iter().any(|field| field.ty.uses_utf16_le());

        self.types
            .iter()
            .any(|declaration| match &declaration.kind {
                TypeKind::Struct { fields, .. } => fields_use_utf16(fields),
                TypeKind::Union(variants) => {
                    variants.iter().any(|variant| match &variant.payload {
                        Payload::Unit => false,
                        Payload::Fields(fields) => fields_use_utf16(fields),
                        Payload::Value(ty) => ty.uses_utf16_le(),
                    })
                }
                TypeKind::Enumeration(_) => false,
            })
    }

    pub fn parse(source: &str) -> Result<Self, DefinitionError> {
        Self::parse_in(source, &mut NoImportResolver)
    }

    pub fn parse_in<R: ImportResolver>(
        source: &str,
        resolver: &mut R,
    ) -> Result<Self, DefinitionError> {
        let mut schema = SchemaParser::new(source, &[])?.parse(resolver)?;

        SchemaCheck::new(&schema).verify()?;
        schema.add_overlays();

        Ok(schema)
    }

    #[must_use]
    pub fn imports(&self) -> &[Import] {
        &self.imports
    }

    #[must_use]
    pub fn uses_typedef(&self) -> bool {
        self.uses_typedef
    }

    #[must_use]
    pub fn types(&self) -> &[TypeDeclaration] {
        &self.types
    }

    /// Includes the schemas imported through an imported schema.
    #[must_use]
    pub fn resolve_origins(&self) -> BTreeMap<&str, Version> {
        self.types
            .iter()
            .filter_map(|declaration| declaration.origin.as_ref())
            .chain(
                self.constants
                    .iter()
                    .filter_map(|constant| constant.origin.as_ref()),
            )
            .map(|origin| (origin.schema.as_str(), origin.version))
            .collect()
    }

    /// Types the definition declares itself are not followed into their fields.
    #[must_use]
    pub fn find_type_origins<'s>(&'s self, ty: &'s TypeRef) -> BTreeMap<&'s str, &'s TypeOrigin> {
        let mut origins = BTreeMap::new();

        self.collect_type_origins(ty, &mut origins);

        origins
    }

    fn collect_type_origins<'s>(
        &'s self,
        ty: &'s TypeRef,
        origins: &mut BTreeMap<&'s str, &'s TypeOrigin>,
    ) {
        match ty {
            TypeRef::List(item, _) | TypeRef::Nullable(item) => {
                self.collect_type_origins(item, origins);
            }
            TypeRef::Record { key, value, .. } => {
                self.collect_type_origins(key, origins);
                self.collect_type_origins(value, origins);
            }
            TypeRef::Declaration(name) => {
                if let Some(origin) = self
                    .find_declaration(name)
                    .and_then(|declaration| declaration.origin.as_ref())
                {
                    origins.insert(origin.schema.as_str(), origin);
                }
            }
            TypeRef::Bool
            | TypeRef::Char
            | TypeRef::String(..)
            | TypeRef::Bytes(_)
            | TypeRef::Number(..) => {}
        }
    }

    fn type_index(&self) -> &HashMap<String, usize> {
        self.type_index.get_or_init(|| {
            let mut index = HashMap::with_capacity(self.types.len());

            for (position, declaration) in self.types.iter().enumerate() {
                index.entry(declaration.name.clone()).or_insert(position);
            }

            index
        })
    }

    #[must_use]
    pub fn find_declaration(&self, name: &str) -> Option<&TypeDeclaration> {
        self.type_index()
            .get(name)
            .map(|&position| &self.types[position])
    }

    pub fn find_declaration_mut(&mut self, name: &str) -> Option<&mut TypeDeclaration> {
        let position = *self.type_index().get(name)?;
        let _ = self.type_index.take();

        self.types.get_mut(position)
    }

    pub fn types_mut(&mut self) -> &mut [TypeDeclaration] {
        let _ = self.type_index.take();

        &mut self.types
    }

    #[must_use]
    pub fn tags(&self) -> &[TagDeclaration] {
        &self.tags
    }

    #[must_use]
    pub fn find_tag_declaration(&self, name: &str) -> Option<&TagDeclaration> {
        self.tags
            .iter()
            .find(|declaration| declaration.name == name)
    }

    #[must_use]
    pub fn resolve_shape<'s>(&'s self, ty: &'s TypeRef) -> TypeShape<'s> {
        TypeShape::resolve(self, ty)
    }

    #[must_use]
    pub fn flatten_fields<'s>(&'s self, fields: &'s [Field]) -> Vec<&'s Field> {
        self.flatten_field_list(fields.iter())
    }

    /// After those of the structs it extends; empty for a union or enumeration.
    #[must_use]
    pub fn resolve_struct_fields<'s>(&'s self, declaration: &'s TypeDeclaration) -> Vec<&'s Field> {
        let TypeKind::Struct { parent, fields } = &declaration.kind else {
            return Vec::new();
        };
        let mut resolved_fields = parent
            .as_deref()
            .and_then(|parent| self.find_declaration(parent))
            .map_or_else(Vec::new, |parent| self.resolve_struct_fields(parent));

        let mut own_fields: Vec<_> = fields.iter().collect();

        own_fields.sort_by_key(|field| field.order);
        resolved_fields.extend(own_fields);

        resolved_fields
    }

    #[must_use]
    pub fn resolve_struct_properties<'s>(
        &'s self,
        declaration: &'s TypeDeclaration,
    ) -> Vec<&'s Field> {
        self.flatten_field_list(self.resolve_struct_fields(declaration).into_iter())
    }

    pub(crate) fn list_own_fields(&self) -> impl Iterator<Item = &Field> {
        self.types
            .iter()
            .filter(|declaration| declaration.origin.is_none())
            .flat_map(|declaration| Self::list_declaration_fields(declaration))
    }

    fn list_declaration_fields(declaration: &TypeDeclaration) -> Vec<&Field> {
        match &declaration.kind {
            TypeKind::Struct { fields, .. } => fields.iter().collect(),
            TypeKind::Union(variants) => variants
                .iter()
                .flat_map(|variant| match &variant.payload {
                    Payload::Fields(fields) => fields.iter().collect(),
                    _ => Vec::new(),
                })
                .collect(),
            TypeKind::Enumeration(_) => Vec::new(),
        }
    }

    pub(crate) fn list_fields(&self) -> impl Iterator<Item = &Field> {
        self.types
            .iter()
            .flat_map(|declaration| Self::list_declaration_fields(declaration))
    }

    #[must_use]
    pub fn find_parent<'s>(&'s self, declaration: &TypeDeclaration) -> Option<&'s TypeDeclaration> {
        match &declaration.kind {
            TypeKind::Struct {
                parent: Some(parent),
                ..
            } => self.find_declaration(parent),
            _ => None,
        }
    }

    #[must_use]
    pub fn has_extensions(&self, declaration: &TypeDeclaration) -> bool {
        self.types.iter().any(|other| {
            matches!(&other.kind, TypeKind::Struct { parent: Some(parent), .. } if *parent == declaration.name)
        })
    }

    fn flatten_field_list<'s>(&'s self, fields: impl Iterator<Item = &'s Field>) -> Vec<&'s Field> {
        fields
            .flat_map(|field| match (&field.ty, field.flatten) {
                (TypeRef::Declaration(name), true) => match self.find_declaration(name) {
                    Some(
                        declaration @ TypeDeclaration {
                            kind: TypeKind::Struct { .. },
                            ..
                        },
                    ) => self.resolve_struct_properties(declaration),
                    _ => vec![field],
                },
                _ => vec![field],
            })
            .collect()
    }

    #[must_use]
    pub fn resolve_tag_value(&self, tag: &Tag) -> Option<Value> {
        let ty = self.find_tag_declaration(&tag.name)?.ty.as_ref()?;

        match self.resolve_value(tag.value.as_ref()?, ty).ok()? {
            Value::StructDefaults => {
                let declaration = self.resolve_struct(ty)?;
                let fields = self
                    .resolve_struct_properties(declaration)
                    .into_iter()
                    .map(|field| {
                        let value = match &field.default {
                            Some(default) => self.resolve_value(default, &field.ty).ok()?,
                            None => Value::Null,
                        };

                        Some((field.name.clone(), value))
                    })
                    .collect::<Option<_>>()?;

                Some(Value::Struct(fields))
            }
            value => Some(value),
        }
    }

    pub(crate) fn push_type(&mut self, declaration: TypeDeclaration) {
        let position = self.types.len();

        if let Some(index) = self.type_index.get_mut() {
            index.entry(declaration.name.clone()).or_insert(position);
        }

        self.types.push(declaration);
    }

    pub(crate) fn push_constant(&mut self, constant: Constant) {
        self.constants.push(constant);
    }

    pub(crate) fn push_tag(&mut self, declaration: TagDeclaration) {
        self.tags.push(declaration);
    }
}
