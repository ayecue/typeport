use proc_macro2::TokenStream;
use quote::quote;
use typedef_schema::{Field, Schema, TagList, Value};

use crate::literal::ToLiteral;
use crate::runtime::{
    RuntimeImportTable, STD_NONE, STD_OPTION, STD_SOME, TYPEDEF_AS_VALUE_REF, TYPEDEF_FIELD_ACCESS,
    TYPEDEF_FIELD_METADATA, TYPEDEF_METADATA, TYPEDEF_TAG, TYPEDEF_TAG_FIELD, TYPEDEF_TAG_VALUE,
    TYPEDEF_VALUE_REF,
};
use crate::type_mapper::names::RustIdent;

pub struct RustMetadata<'s> {
    schema: &'s Schema,
    runtime: &'s RuntimeImportTable,
}

impl<'s> RustMetadata<'s> {
    #[must_use]
    pub fn new(schema: &'s Schema, runtime: &'s RuntimeImportTable) -> Self {
        Self { schema, runtime }
    }

    #[must_use]
    pub fn generate_tags(&self, tags: &TagList) -> TokenStream {
        let typedef_tag = self.runtime.item(TYPEDEF_TAG);
        let tags = tags.tags().iter().map(|tag| {
            let name = &tag.name;
            let value = self.generate_tag_value(self.schema.resolve_tag_value(tag));

            quote!(#typedef_tag { name: #name, value: #value })
        });

        quote!(&[#(#tags),*])
    }

    fn generate_tag_value(&self, value: Option<Value>) -> TokenStream {
        let [typedef_tag_value, typedef_tag_field] =
            self.runtime.items([TYPEDEF_TAG_VALUE, TYPEDEF_TAG_FIELD]);

        match value {
            None | Some(Value::Null) => quote!(#typedef_tag_value::Flag),
            Some(Value::Bool(value)) => quote!(#typedef_tag_value::Bool(#value)),
            Some(Value::Integer(value)) => {
                let value = value.to_literal();

                quote!(#typedef_tag_value::Integer(#value))
            }
            Some(Value::Float(value)) => {
                let value = value.to_literal();

                quote!(#typedef_tag_value::Float(#value))
            }
            Some(Value::Text(value)) => quote!(#typedef_tag_value::Text(#value)),
            Some(Value::Char(value)) => quote!(#typedef_tag_value::Char(#value)),
            Some(Value::Member { name, value }) => {
                quote!(#typedef_tag_value::Member { name: #name, value: #value })
            }
            Some(Value::Struct(fields)) => {
                let fields = fields.into_iter().map(|(name, value)| {
                    let value = self.generate_tag_value(Some(value));

                    quote!(#typedef_tag_field { name: #name, value: #value })
                });

                quote!(#typedef_tag_value::Fields(&[#(#fields),*]))
            }
            Some(Value::List(_) | Value::Record(_) | Value::StructDefaults) => {
                unreachable!("SchemaCheck verifies that tag values are literals or structs of them")
            }
        }
    }

    #[must_use]
    pub fn generate_field_metadata(&self, fields: &[&Field]) -> TokenStream {
        let typedef_field_metadata = self.runtime.item(TYPEDEF_FIELD_METADATA);
        let fields = fields.iter().map(|field| {
            let name = &field.name;
            let tags = self.generate_tags(&field.tags);

            quote!(#typedef_field_metadata { name: #name, tags: #tags })
        });

        quote!(&[#(#fields),*])
    }

    #[must_use]
    pub fn generate_structure_metadata(
        &self,
        ty: &TokenStream,
        generics: Option<&TokenStream>,
        tags: &TagList,
        fields: &[&Field],
    ) -> TokenStream {
        let [
            std_option,
            typedef_value_ref,
            std_none,
            std_some,
            typedef_as_value_ref,
            typedef_metadata,
            typedef_tag,
            typedef_field_metadata,
            typedef_field_access,
        ] = self.runtime.items([
            STD_OPTION,
            TYPEDEF_VALUE_REF,
            STD_NONE,
            STD_SOME,
            TYPEDEF_AS_VALUE_REF,
            TYPEDEF_METADATA,
            TYPEDEF_TAG,
            TYPEDEF_FIELD_METADATA,
            TYPEDEF_FIELD_ACCESS,
        ]);
        let tags = self.generate_tags(tags);
        let field_tags = self.generate_field_metadata(fields);
        let find_field = if fields.is_empty() {
            quote! {
                fn find_field(&self, _: &str) -> #std_option<#typedef_value_ref<'_>> {
                    #std_none
                }
            }
        } else {
            let lookups = fields.iter().map(|field| {
                let name = &field.name;
                let ident = field.name.to_snake_ident();

                quote!(#name => #std_some(#typedef_as_value_ref::as_value_ref(&self.#ident)),)
            });

            quote! {
                fn find_field(&self, name: &str) -> #std_option<#typedef_value_ref<'_>> {
                    match name {
                        #(#lookups)*
                        _ => #std_none,
                    }
                }
            }
        };

        quote! {
            impl #generics #typedef_metadata for #ty {
                const TAGS: &'static [#typedef_tag] = #tags;
                const FIELDS: &'static [#typedef_field_metadata] = #field_tags;
            }

            impl #generics #typedef_field_access for #ty {
                fn fields(&self) -> &'static [#typedef_field_metadata] {
                    Self::FIELDS
                }

                #find_field
            }

            impl #generics #typedef_as_value_ref for #ty {
                fn as_value_ref(&self) -> #typedef_value_ref<'_> {
                    #typedef_value_ref::Struct(self)
                }
            }
        }
    }
}
