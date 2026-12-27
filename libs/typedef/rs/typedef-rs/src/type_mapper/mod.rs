mod derive_set;
pub(crate) mod names;

use std::cell::OnceCell;
use std::collections::HashMap;

pub use derive_set::DeriveSet;
use proc_macro2::{Literal, TokenStream};
use quote::{format_ident, quote};
use syn::Path;
use typedef_schema::{Field, Import, NumberKind, Schema, TypeShape, Value};

use crate::imports::ImportModuleTable;
use crate::literal::ToLiteral;
use crate::runtime::{
    RuntimeImportTable, STD_BTREE_MAP, STD_NONE, STD_OPTION, STD_SOME, STD_STRING, STD_VEC,
    TYPEDEF_BYTES, TYPEDEF_FIXED32, TYPEDEF_FIXED64,
};
use crate::type_mapper::names::RustIdent;

/// Controls literal inference and conversion at a value's position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValuePosition {
    Inference,
    /// A conversion with `into`, as of a text or a list into a `Cow`.
    Conversion,
    /// A reference, as a text into a `&str`.
    Reference,
    /// `into` does not infer a converted list item's type, so its numeric literals carry it (`1u32`).
    ListItem,
}

pub struct RustTypeMapper<'s> {
    schema: &'s Schema,
    type_module: Option<&'s Path>,
    imports: Option<&'s ImportModuleTable>,
    runtime: &'s RuntimeImportTable,
    derives: OnceCell<HashMap<&'s str, DeriveSet>>,
}

impl<'s> RustTypeMapper<'s> {
    #[must_use]
    pub fn new(
        schema: &'s Schema,
        type_module: Option<&'s Path>,
        runtime: &'s RuntimeImportTable,
    ) -> Self {
        Self {
            schema,
            type_module,
            imports: None,
            runtime,
            derives: OnceCell::new(),
        }
    }

    #[must_use]
    pub fn with_imports(mut self, imports: &'s ImportModuleTable) -> Self {
        self.imports = Some(imports);

        self
    }

    #[must_use]
    pub fn runtime(&self) -> &'s RuntimeImportTable {
        self.runtime
    }

    #[must_use]
    pub fn schema(&self) -> &'s Schema {
        self.schema
    }

    #[must_use]
    pub fn resolve_shape(&self, ty: &'s typedef_schema::TypeRef) -> TypeShape<'s> {
        self.schema.resolve_shape(ty)
    }

    #[must_use]
    pub fn map_declared_type(&self, name: &str) -> TokenStream {
        self.map_declared_item(name, <str as RustIdent>::to_ident)
    }

    /// `to_ident` receives the declaration name without an import alias.
    #[must_use]
    pub fn map_declared_item(
        &self,
        name: &str,
        to_ident: impl FnOnce(&str) -> syn::Ident,
    ) -> TokenStream {
        self.map_type_with_ident(name, &to_ident(Import::strip_alias(name)))
    }

    #[must_use]
    pub fn map_type_with_ident(&self, name: &str, ident: &syn::Ident) -> TokenStream {
        match self.resolve_module(name) {
            Some(module) => quote!(#module::#ident),
            None => quote!(#ident),
        }
    }

    #[must_use]
    pub fn is_import(&self, name: &str) -> bool {
        self.schema
            .find_declaration(name)
            .is_some_and(|declaration| declaration.origin.is_some())
    }

    fn resolve_module(&self, name: &str) -> Option<&'s Path> {
        let origin = self
            .schema
            .find_declaration(name)
            .and_then(|declaration| declaration.origin.as_ref());

        match origin {
            Some(origin) => self
                .imports
                .and_then(|imports| imports.find(&origin.schema)),
            None => self.type_module,
        }
    }

    #[must_use]
    pub fn map_type(&self, shape: &TypeShape<'_>) -> TokenStream {
        let [
            std_string,
            typedef_bytes,
            typedef_fixed32,
            typedef_fixed64,
            std_vec,
            std_btree_map,
            std_option,
        ] = self.runtime.items([
            STD_STRING,
            TYPEDEF_BYTES,
            TYPEDEF_FIXED32,
            TYPEDEF_FIXED64,
            STD_VEC,
            STD_BTREE_MAP,
            STD_OPTION,
        ]);

        match shape {
            TypeShape::Bool => quote!(bool),
            TypeShape::Char => quote!(char),
            TypeShape::String(..) => quote!(#std_string),
            TypeShape::Bytes(_) => quote!(#typedef_bytes),
            TypeShape::Number(NumberKind::Fixed32, _) => quote!(#typedef_fixed32),
            TypeShape::Number(NumberKind::Fixed64, _) => quote!(#typedef_fixed64),
            TypeShape::Number(kind, _) => {
                let ident = format_ident!("{}", kind.keyword());

                quote!(#ident)
            }
            TypeShape::List(item, _) => {
                let item = self.map_type(item);

                quote!(#std_vec<#item>)
            }
            TypeShape::Record { key, value, .. } => {
                let (key, value) = (self.map_type(key), self.map_type(value));

                quote!(#std_btree_map<#key, #value>)
            }
            TypeShape::Nullable(inner) => {
                let inner = self.map_type(inner);

                quote!(#std_option<#inner>)
            }
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                self.map_declared_type(name)
            }
        }
    }

    #[must_use]
    pub fn map_field(&self, field: &'s Field) -> TokenStream {
        let ty = self.map_type(&self.resolve_shape(&field.ty));

        self.wrap_optional(field, ty)
    }

    #[must_use]
    pub fn wrap_optional(&self, field: &Field, ty: TokenStream) -> TokenStream {
        let std_option = self.runtime.item(STD_OPTION);

        if field.optional {
            quote!(#std_option<#ty>)
        } else {
            ty
        }
    }

    /// Numeric literals rely on the type at the value's position.
    #[must_use]
    pub fn map_value(&self, value: &Value, shape: &TypeShape<'_>) -> TokenStream {
        self.map_value_at(value, shape, ValuePosition::Inference)
    }

    /// Text and list values convert into `Cow`.
    #[must_use]
    pub fn map_cow_value(&self, value: &Value, shape: &TypeShape<'_>) -> TokenStream {
        self.map_value_at(value, shape, ValuePosition::Conversion)
    }

    /// Text values remain references.
    #[must_use]
    pub fn map_reference_value(&self, value: &Value, shape: &TypeShape<'_>) -> TokenStream {
        self.map_value_at(value, shape, ValuePosition::Reference)
    }

    #[must_use]
    pub fn map_field_value(
        &self,
        value: &Value,
        shape: &TypeShape<'_>,
        is_cow: bool,
    ) -> TokenStream {
        if is_cow {
            self.map_cow_value(value, shape)
        } else {
            self.map_value(value, shape)
        }
    }

    fn map_value_at(
        &self,
        value: &Value,
        shape: &TypeShape<'_>,
        position: ValuePosition,
    ) -> TokenStream {
        let [
            std_none,
            std_some,
            typedef_fixed32,
            typedef_fixed64,
            std_btree_map,
        ] = self.runtime.items([
            STD_NONE,
            STD_SOME,
            TYPEDEF_FIXED32,
            TYPEDEF_FIXED64,
            STD_BTREE_MAP,
        ]);
        let has_inferred_type = position != ValuePosition::ListItem;

        match (value, shape) {
            (Value::Null, _) => quote!(#std_none),
            (_, TypeShape::Nullable(inner)) => {
                let inner = self.map_value_at(value, inner, position);

                quote!(#std_some(#inner))
            }
            (Value::Bool(value), _) => quote!(#value),
            (Value::Char(value), _) => quote!(#value),
            (Value::Text(value), TypeShape::String(typedef_schema::StringEncoding::Utf8, _))
                if position == ValuePosition::Reference =>
            {
                quote!(#value)
            }
            (Value::Text(value), _) => quote!(#value.into()),
            (Value::Integer(value), TypeShape::Number(NumberKind::Fixed32, _)) => {
                let value = Self::narrow::<u32>(*value).to_literal();

                quote!(#typedef_fixed32(#value))
            }
            (Value::Integer(value), TypeShape::Number(NumberKind::Fixed64, _)) => {
                let value = Self::narrow::<u64>(*value).to_literal();

                quote!(#typedef_fixed64(#value))
            }
            (Value::Integer(value), TypeShape::Number(kind, _)) => {
                Self::map_integer(*value, *kind, has_inferred_type)
            }
            (Value::Float(value), TypeShape::Number(NumberKind::F32, _)) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "an f32 literal rounds to the nearest f32, as Rust's own does"
                )]
                let value = *value as f32;
                let value = if has_inferred_type {
                    value.to_literal()
                } else {
                    Literal::f32_suffixed(value)
                };

                quote!(#value)
            }
            (Value::Float(value), _) => {
                let value = if has_inferred_type {
                    value.to_literal()
                } else {
                    Literal::f64_suffixed(*value)
                };

                quote!(#value)
            }
            (Value::Member { name, .. }, TypeShape::Enumeration(enumeration)) => {
                let ty = self.map_declared_type(enumeration);
                let member = name.to_ident();

                quote!(#ty::#member)
            }
            (Value::List(items), TypeShape::List(item, _)) => {
                let item_position = match position {
                    ValuePosition::Conversion => ValuePosition::ListItem,
                    ValuePosition::Inference
                    | ValuePosition::Reference
                    | ValuePosition::ListItem => position,
                };
                let items = items
                    .iter()
                    .map(|value| self.map_value_at(value, item, item_position));

                if position == ValuePosition::Conversion {
                    quote!(vec![#(#items),*].into())
                } else {
                    quote!(vec![#(#items),*])
                }
            }
            (Value::Record(entries), TypeShape::Record { key, value, .. }) => {
                let entry_position = match position {
                    ValuePosition::Conversion => ValuePosition::Inference,
                    ValuePosition::Inference
                    | ValuePosition::Reference
                    | ValuePosition::ListItem => position,
                };
                let entries = entries.iter().map(|(entry_key, entry_value)| {
                    let (entry_key, entry_value) = (
                        self.map_value_at(entry_key, key, entry_position),
                        self.map_value_at(entry_value, value, entry_position),
                    );

                    quote!((#entry_key, #entry_value))
                });

                quote!(#std_btree_map::from([#(#entries),*]))
            }
            (Value::StructDefaults, TypeShape::Struct(name)) => {
                let ty = self.map_declared_type(name);

                quote!(#ty::default())
            }
            _ => unreachable!("SchemaCheck verifies that values match their types"),
        }
    }

    #[must_use]
    pub fn map_constant_type(&self, shape: &TypeShape<'_>) -> TokenStream {
        match shape {
            TypeShape::String(..) => quote!(&str),
            _ => self.map_type(shape),
        }
    }

    #[must_use]
    pub fn map_constant_value(&self, value: &Value, shape: &TypeShape<'_>) -> TokenStream {
        match value {
            Value::Text(text) => quote!(#text),
            _ => self.map_value(value, shape),
        }
    }

    fn narrow<T: TryFrom<i128>>(value: i128) -> T {
        T::try_from(value)
            .ok()
            .expect("SchemaCheck verifies that literals are within their types")
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "an integer literal of a float type rounds to the nearest float, as Rust's own does"
    )]
    fn map_integer(value: i128, kind: NumberKind, has_inferred_type: bool) -> TokenStream {
        let literal = match (kind, has_inferred_type) {
            (NumberKind::F32, true) => (value as f32).to_literal(),
            (NumberKind::F64, true) => (value as f64).to_literal(),
            (NumberKind::Fixed32 | NumberKind::Fixed64, _) => {
                unreachable!("fixed integers wrap")
            }
            (_, true) => value.to_literal(),
            (NumberKind::U8, false) => Literal::u8_suffixed(Self::narrow(value)),
            (NumberKind::U16, false) => Literal::u16_suffixed(Self::narrow(value)),
            (NumberKind::U32, false) => Literal::u32_suffixed(Self::narrow(value)),
            (NumberKind::U64, false) => Literal::u64_suffixed(Self::narrow(value)),
            (NumberKind::I8, false) => Literal::i8_suffixed(Self::narrow(value)),
            (NumberKind::I16, false) => Literal::i16_suffixed(Self::narrow(value)),
            (NumberKind::I32, false) => Literal::i32_suffixed(Self::narrow(value)),
            (NumberKind::I64, false) => Literal::i64_suffixed(Self::narrow(value)),
            (NumberKind::F32, false) => Literal::f32_suffixed(value as f32),
            (NumberKind::F64, false) => Literal::f64_suffixed(value as f64),
        };

        quote!(#literal)
    }
}
