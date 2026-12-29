mod analysis;
mod strings;
mod validations;

use std::cell::OnceCell;
use std::collections::HashSet;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Ident, Path};
use typecast_binary_layout::{BinaryLayout, FieldPlan};
use typecast_rs::RustImportMinorBuilder;
use typedef_rs::runtime::{STD_BTREE_MAP, STD_COW, STD_OPTION, STD_STRING, STD_VEC, TYPEDEF_BYTES};
use typedef_rs::{
    ImportModuleTable, RuntimeImportTable, RustIdent, RustTypeMapper, RustValidation,
};
use typedef_schema::{Import, Name, StringEncoding, TypeShape, Value};

use crate::binary::ref_ident::RefIdent;
use crate::{BinaryLayoutCodec, CodecRefTable};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Value,
    Reference,
    Ref,
}

pub struct BinaryTypeMapper<'a> {
    codec: &'a dyn BinaryLayoutCodec,
    layout: &'a BinaryLayout<'a>,
    rust: RustTypeMapper<'a>,
    validation: RustValidation<'a>,
    import_minors: RustImportMinorBuilder<'a>,
    uses_codec_structs: bool,
    plain_types: OnceCell<HashSet<&'a str>>,
}

impl<'a> BinaryTypeMapper<'a> {
    /// # Panics
    ///
    /// When `layout` has another flag width than `codec`.
    pub fn new(
        codec: &'a dyn BinaryLayoutCodec,
        layout: &'a BinaryLayout<'a>,
        type_module: Option<&'a Path>,
        runtime: &'a RuntimeImportTable,
    ) -> Self {
        let schema = layout.schema();

        assert_eq!(
            layout.flag_width(),
            codec.flag_width(),
            "the layout has the codec's flag width"
        );

        Self {
            codec,
            layout,
            rust: RustTypeMapper::new(schema, type_module, runtime),
            validation: RustValidation::new(schema, layout.requirements(), runtime),
            import_minors: RustImportMinorBuilder::new(schema, layout.additions(), runtime),
            uses_codec_structs: false,
            plain_types: OnceCell::new(),
        }
    }

    #[must_use]
    pub fn with_imports(mut self, imports: &'a ImportModuleTable) -> Self {
        self.rust = self.rust.with_imports(imports);

        self
    }

    #[must_use]
    pub fn with_codec_structs(mut self) -> Self {
        self.uses_codec_structs = true;

        self
    }

    pub fn uses_codec_structs(&self) -> bool {
        self.uses_codec_structs
    }

    pub fn is_local_declaration(&self, name: &str) -> bool {
        self.uses_codec_structs
            && self.layout.find_type(name).is_some()
            && !self.rust.is_import(name)
    }

    pub fn uses_local_codec(&self, shape: &TypeShape<'_>) -> bool {
        if !self.uses_codec_structs {
            return false;
        }

        match shape {
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                self.is_local_declaration(name)
            }
            TypeShape::Nullable(inner) | TypeShape::List(inner, _) => self.uses_local_codec(inner),
            TypeShape::Record { key, value, .. } => {
                self.uses_local_codec(key) || self.uses_local_codec(value)
            }
            _ => false,
        }
    }

    pub fn format_codec_ident(name: &str) -> Ident {
        format!(
            "{}Codec",
            Name::from_pascal(Import::strip_alias(name)).to_pascal()
        )
        .to_ident()
    }

    pub fn codec_encoder_ident(&self) -> Ident {
        let is_taken = |candidate: &str| {
            self.rust.schema().types().iter().any(|declaration| {
                if declaration.origin.is_some() {
                    return false;
                }

                let name = declaration.name.as_str();

                Self::format_codec_ident(name) == candidate || name.to_ref_ident() == candidate
            })
        };

        if !is_taken("CodecEncoder") {
            return "CodecEncoder".to_ident();
        }

        let mut suffix = 2_u32;

        loop {
            let candidate = format!("CodecEncoder{suffix}");

            if !is_taken(&candidate) {
                return candidate.to_ident();
            }

            suffix += 1;
        }
    }

    pub fn codec(&self) -> &'a dyn BinaryLayoutCodec {
        self.codec
    }

    pub fn codec_items(&self) -> CodecRefTable<'a> {
        self.codec.items().bind(self.rust.runtime())
    }

    pub fn layout(&self) -> &'a BinaryLayout<'a> {
        self.layout
    }

    pub fn rust(&self) -> &RustTypeMapper<'a> {
        &self.rust
    }

    pub(crate) fn map_number(&self, kind: typedef_schema::NumberKind) -> TokenStream2 {
        static ANY_RANGE: typedef_schema::Range = typedef_schema::Range {
            min: None,
            max: None,
        };

        self.rust.map_type(&TypeShape::Number(kind, &ANY_RANGE))
    }

    pub fn validation(&self) -> &RustValidation<'a> {
        &self.validation
    }

    pub fn import_minors(&self) -> &RustImportMinorBuilder<'a> {
        &self.import_minors
    }

    pub fn map_declared_ref(&self, name: &str) -> TokenStream2 {
        let ty = if self.is_local_declaration(name) {
            let ident = Import::strip_alias(name).to_ref_ident();

            quote!(#ident)
        } else {
            self.rust
                .map_declared_item(name, <str as RefIdent>::to_ref_ident)
        };

        quote!(#ty<'a>)
    }

    pub fn map_cow_type(&self, ty: &TypeShape<'_>) -> TokenStream2 {
        let [std_cow, std_option] = self.rust.runtime().items([STD_COW, STD_OPTION]);

        match ty {
            TypeShape::String(..) => quote!(#std_cow<'a, str>),
            TypeShape::List(item, _) => {
                let item = self.rust.map_type(item);

                quote!(#std_cow<'a, [#item]>)
            }
            TypeShape::Nullable(inner) => {
                let inner = self.map_cow_type(inner);

                quote!(#std_option<#inner>)
            }
            _ => self.rust.map_type(ty),
        }
    }

    pub fn map_reference(&self, ty: &TypeShape<'_>) -> TokenStream2 {
        let [std_vec, std_btree_map, std_option] =
            self.rust
                .runtime()
                .items([STD_VEC, STD_BTREE_MAP, STD_OPTION]);

        match ty {
            TypeShape::String(StringEncoding::Utf8, _) => quote!(&'a str),
            TypeShape::String(StringEncoding::Utf16Le, _) => self.map_cow_type(ty),
            TypeShape::Bytes(_) => quote!(&'a [u8]),
            TypeShape::List(item, _) => {
                let item = self.map_reference(item);

                quote!(#std_vec<#item>)
            }
            TypeShape::Record { key, value, .. } => {
                let (key, value) = (self.map_reference(key), self.map_reference(value));

                quote!(#std_btree_map<#key, #value>)
            }
            TypeShape::Nullable(inner) => {
                let inner = self.map_reference(inner);

                quote!(#std_option<#inner>)
            }
            TypeShape::Struct(name) | TypeShape::Union(name) if !self.is_plain(ty) => {
                self.map_declared_ref(name)
            }
            _ => self.rust.map_type(ty),
        }
    }

    pub fn to_owned_value(
        &self,
        value: &TokenStream2,
        ty: &TypeShape<'_>,
        form: Form,
    ) -> TokenStream2 {
        self.to_owned_conversion(value, ty, form)
            .unwrap_or_else(|| value.clone())
    }

    pub fn to_owned_optional_value(
        &self,
        value: &TokenStream2,
        ty: &TypeShape<'_>,
        form: Form,
    ) -> TokenStream2 {
        match self.generate_owned_mapping(&quote!(value), ty, form) {
            Some(mapping) => quote!(#value.map(#mapping)),
            None => value.clone(),
        }
    }

    /// `None` means `value` requires no conversion.
    fn to_owned_conversion(
        &self,
        value: &TokenStream2,
        ty: &TypeShape<'_>,
        form: Form,
    ) -> Option<TokenStream2> {
        let [std_cow, std_string, typedef_bytes, std_vec] =
            self.rust
                .runtime()
                .items([STD_COW, STD_STRING, TYPEDEF_BYTES, STD_VEC]);

        match ty {
            TypeShape::String(..) if form == Form::Reference => {
                Some(quote!(#std_cow::Owned(#std_string::from(#value))))
            }
            TypeShape::String(..) => Some(quote!(#std_string::from(#value))),
            TypeShape::Bytes(_) => Some(quote!(#typedef_bytes(#std_vec::from(#value)))),
            TypeShape::List(item, _) => {
                let list = if self.is_plain(item) {
                    None
                } else {
                    self.generate_owned_mapping(&quote!(item), item, Form::Value)
                        .map(|mapping| quote!(#value.into_iter().map(#mapping).collect()))
                };

                if form == Form::Reference {
                    let list = list.unwrap_or_else(|| value.clone());

                    Some(quote!(#std_cow::Owned(#list)))
                } else {
                    list
                }
            }
            TypeShape::Record {
                key: key_shape,
                value: value_shape,
                ..
            } => {
                let key = self.to_owned_conversion(&quote!(key), key_shape, Form::Value);
                let entry = self.to_owned_conversion(&quote!(value), value_shape, Form::Value);

                if key.is_none() && entry.is_none() {
                    return None;
                }

                let key = key.unwrap_or_else(|| quote!(key));
                let entry = entry.unwrap_or_else(|| quote!(value));

                Some(quote!(#value.into_iter().map(|(key, value)| (#key, #entry)).collect()))
            }
            TypeShape::Nullable(inner) => self
                .generate_owned_mapping(&quote!(value), inner, form)
                .map(|mapping| quote!(#value.map(#mapping))),
            TypeShape::Struct(_) | TypeShape::Union(_) if !self.is_plain(ty) => {
                Some(quote!(#value.into_owned()))
            }
            _ => None,
        }
    }

    /// Produces a mapping function only when `parameter` requires conversion.
    fn generate_owned_mapping(
        &self,
        parameter: &TokenStream2,
        ty: &TypeShape<'_>,
        form: Form,
    ) -> Option<TokenStream2> {
        let std_string = self.rust.runtime().item(STD_STRING);

        match ty {
            TypeShape::String(..) if form != Form::Reference => Some(quote!(#std_string::from)),
            TypeShape::Struct(name) | TypeShape::Union(name) if !self.is_plain(ty) => {
                let reference = if self.is_local_declaration(name) {
                    let ident = Import::strip_alias(name).to_ref_ident();

                    quote!(#ident)
                } else {
                    self.rust
                        .map_declared_item(name, <str as RefIdent>::to_ref_ident)
                };

                Some(quote!(#reference::into_owned))
            }
            _ => self
                .to_owned_conversion(parameter, ty, form)
                .map(|item| quote!(|#parameter| #item)),
        }
    }

    pub fn is_copy(&self, ty: &TypeShape<'_>, form: Form) -> bool {
        match (ty, form) {
            (TypeShape::String(StringEncoding::Utf8, _) | TypeShape::Bytes(_), Form::Ref) => true,
            (TypeShape::Nullable(inner), _) => self.is_copy(inner, form),
            _ => self.rust.resolve_derives(ty).copy,
        }
    }

    pub fn map_form_value(&self, value: &Value, shape: &TypeShape<'_>, form: Form) -> TokenStream2 {
        match form {
            Form::Value => self.rust.map_value(value, shape),
            Form::Reference => self.rust.map_cow_value(value, shape),
            Form::Ref => self.rust.map_reference_value(value, shape),
        }
    }

    pub fn map_field(&self, field: &FieldPlan<'_>, form: Form) -> TokenStream2 {
        let std_option = self.rust.runtime().item(STD_OPTION);
        let ty = match form {
            Form::Value => self.rust.map_type(&field.ty),
            Form::Reference => self.map_cow_type(&field.ty),
            Form::Ref => self.map_reference(&field.ty),
        };

        if field.field.optional {
            quote!(#std_option<#ty>)
        } else {
            ty
        }
    }
}
