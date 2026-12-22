use proc_macro2::TokenStream;
use quote::quote;
use typedef_schema::{Field, Payload, TypeDeclaration, Variant};

use super::RustDeclarationBuilder;
use crate::MatchBranchTable;
use crate::runtime::{
    STD_VEC, TYPEDEF_AS_VALUE_REF, TYPEDEF_METADATA, TYPEDEF_TAG, TYPEDEF_VALUE_REF,
};
use crate::type_mapper::names::{RustDocumentation, RustIdent};

impl<'s> RustDeclarationBuilder<'_, 's> {
    pub(super) fn generate_union(
        &self,
        declaration: &'s TypeDeclaration,
        variants: &'s [Variant],
    ) -> TokenStream {
        let docs = declaration.docs.to_doc_attributes();
        let ident = declaration.name.to_pascal_ident();
        let derives =
            Self::generate_derive_attribute(self.types.resolve_type_derives(declaration), &[]);
        let members = variants.iter().map(|variant| {
            let docs = variant.docs.to_doc_attributes();
            let ident = variant.name.to_pascal_ident();

            match &variant.payload {
                Payload::Unit => quote! { #docs #ident },
                Payload::Value(ty) => {
                    let ty = self.types.map_type(&self.types.resolve_shape(ty));

                    quote! { #docs #ident(#ty) }
                }
                Payload::Fields(fields) => {
                    let fields = fields.iter().map(|field| {
                        let docs = field.docs.to_doc_attributes();
                        let ident = field.name.to_snake_ident();
                        let ty = self.types.map_field(field);

                        quote! { #docs #ident: #ty }
                    });

                    quote! { #docs #ident { #(#fields),* } }
                }
            }
        });
        let validations: Vec<_> = variants
            .iter()
            .map(|variant| self.generate_variant_validation(variant))
            .collect();
        let validation = validations.iter().any(Option::is_some).then(|| {
            let mut cases = Vec::new();
            let mut empty_branches = MatchBranchTable::default();

            for (variant, validation) in variants.iter().zip(validations) {
                match validation {
                    Some(validation) => cases.push(validation),
                    None => {
                        let ident = variant.name.to_pascal_ident();
                        let pattern = match variant.payload {
                            Payload::Unit => quote!(Self::#ident),
                            Payload::Value(_) => quote!(Self::#ident(..)),
                            Payload::Fields(_) => quote!(Self::#ident { .. }),
                        };

                        empty_branches.add(pattern, quote!({}));
                    }
                }
            }

            quote! {
                match self {
                    #(#cases)*
                    #empty_branches
                }
            }
        });
        let validatable =
            self.generate_validatable_impl(&quote!(#ident), None, &quote!(#validation));
        let metadata = self.generate_union_metadata(declaration, variants);

        quote! {
            #docs
            #derives
            pub enum #ident {
                #(#members,)*
            }

            #validatable

            #metadata
        }
    }

    fn generate_variant_validation(&self, variant: &'s Variant) -> Option<TokenStream> {
        let ident = variant.name.to_pascal_ident();

        match &variant.payload {
            Payload::Unit => None,
            Payload::Value(ty) => self
                .validation
                .generate_value_validation(&quote!(value), &self.types.resolve_shape(ty), None)
                .map(|validation| quote! { Self::#ident(value) => { #validation } }),
            Payload::Fields(fields) => {
                let variant_fields: Vec<&Field> = fields.iter().collect();
                let validation =
                    self.validation
                        .generate_field_validations(&variant_fields, |field| {
                            let binding = field.name.to_binding_ident();

                            quote!(#binding)
                        });

                if validation.is_empty() {
                    return None;
                }

                let validation_fields: Vec<&Field> = fields
                    .iter()
                    .filter(|field| {
                        self.validation
                            .requires(&self.types.resolve_shape(&field.ty))
                    })
                    .collect();
                let remainder = (validation_fields.len() < fields.len()).then(|| quote!(, ..));
                let bindings = Self::generate_bindings(validation_fields);

                Some(quote! {
                    Self::#ident { #bindings #remainder } => { #validation }
                })
            }
        }
    }

    fn generate_union_metadata(
        &self,
        declaration: &'s TypeDeclaration,
        variants: &'s [Variant],
    ) -> TokenStream {
        let [
            typedef_value_ref,
            std_vec,
            typedef_as_value_ref,
            typedef_metadata,
            typedef_tag,
        ] = self.types.runtime().items([
            TYPEDEF_VALUE_REF,
            STD_VEC,
            TYPEDEF_AS_VALUE_REF,
            TYPEDEF_METADATA,
            TYPEDEF_TAG,
        ]);
        let ident = declaration.name.to_pascal_ident();
        let union_tags = self.tags.generate_tags(&declaration.tags);
        let values = variants.iter().map(|variant| {
            let ident = variant.name.to_pascal_ident();
            let name = &variant.name;
            let tags = self.tags.generate_tags(&variant.tags);

            match &variant.payload {
                Payload::Unit => quote! {
                    Self::#ident => #typedef_value_ref::Variant {
                        name: #name,
                        tags: #tags,
                        fields: &[],
                        values: #std_vec::new(),
                    },
                },
                Payload::Value(_) => quote! {
                    Self::#ident(value) => #typedef_value_ref::Variant {
                        name: #name,
                        tags: #tags,
                        fields: &[],
                        values: vec![#typedef_as_value_ref::as_value_ref(value)],
                    },
                },
                Payload::Fields(fields) => {
                    let bindings = Self::generate_bindings(fields);
                    let field_tags = self
                        .tags
                        .generate_field_metadata(&fields.iter().collect::<Vec<_>>());
                    let values = fields.iter().map(|field| {
                        let binding = field.name.to_binding_ident();

                        quote!(#typedef_as_value_ref::as_value_ref(#binding))
                    });

                    quote! {
                        Self::#ident { #bindings } => #typedef_value_ref::Variant {
                            name: #name,
                            tags: #tags,
                            fields: #field_tags,
                            values: vec![#(#values),*],
                        },
                    }
                }
            }
        });
        let scrutinee = if variants.is_empty() {
            quote!(*self)
        } else {
            quote!(self)
        };

        quote! {
            impl #typedef_metadata for #ident {
                const TAGS: &'static [#typedef_tag] = #union_tags;
            }

            impl #typedef_as_value_ref for #ident {
                fn as_value_ref(&self) -> #typedef_value_ref<'_> {
                    match #scrutinee {
                        #(#values)*
                    }
                }
            }
        }
    }
}
