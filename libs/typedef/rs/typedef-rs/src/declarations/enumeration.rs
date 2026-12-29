use proc_macro2::TokenStream;
use quote::quote;
use typedef_schema::{Member, TypeDeclaration};

use super::RustDeclarationBuilder;
use crate::MatchBranchTable;
use crate::literal::ToLiteral;
use crate::runtime::{
    STD_ERR, STD_FROM, STD_FROM_STR, STD_OK, STD_RESULT, STD_TRY_FROM, TYPEDEF_AS_VALUE_REF,
    TYPEDEF_MEMBER_TEXT_ERROR, TYPEDEF_METADATA, TYPEDEF_RECORD_KEY, TYPEDEF_TAG,
    TYPEDEF_VALUE_REF,
};
use crate::type_mapper::DeriveSet;
use crate::type_mapper::names::{RustDocumentation, RustIdent};

impl<'s> RustDeclarationBuilder<'_, 's> {
    pub(super) fn generate_enumeration(
        &self,
        declaration: &'s TypeDeclaration,
        members: &'s [Member],
    ) -> TokenStream {
        let [
            typedef_value_ref,
            std_from,
            std_try_from,
            std_result,
            std_ok,
            std_err,
            typedef_metadata,
            typedef_tag,
            typedef_record_key,
            std_from_str,
            typedef_member_text_error,
            typedef_as_value_ref,
        ] = self.types.runtime().items([
            TYPEDEF_VALUE_REF,
            STD_FROM,
            STD_TRY_FROM,
            STD_RESULT,
            STD_OK,
            STD_ERR,
            TYPEDEF_METADATA,
            TYPEDEF_TAG,
            TYPEDEF_RECORD_KEY,
            STD_FROM_STR,
            TYPEDEF_MEMBER_TEXT_ERROR,
            TYPEDEF_AS_VALUE_REF,
        ]);
        let docs = declaration.docs.to_doc_attributes();
        let ident = declaration.name.to_pascal_ident();
        let derives = Self::generate_derive_attribute(DeriveSet::ALL, &["PartialOrd", "Ord"]);
        let variants = members.iter().map(|member| {
            let docs = member.docs.to_doc_attributes();
            let ident = member.name.to_pascal_ident();

            quote! { #docs #ident }
        });
        let idents: Vec<_> = members
            .iter()
            .map(|member| member.name.to_pascal_ident())
            .collect();
        let texts: Vec<String> = members
            .iter()
            .map(|member| declaration.to_item_text(&member.name))
            .collect();
        let enumeration = &declaration.name;
        let key_minor_method = members
            .iter()
            .any(|member| self.additions.resolve_member_minor(member) > 0)
            .then(|| {
                let branches: MatchBranchTable = members
                    .iter()
                    .zip(&idents)
                    .map(|(member, ident)| {
                        let minor = self.additions.resolve_member_minor(member).to_literal();

                        (quote!(Self::#ident), quote!(#minor))
                    })
                    .collect();

                quote! {
                    fn key_minor(&self) -> u16 {
                        match self { #branches }
                    }
                }
            });
        let values: Vec<_> = Member::resolve_values(members)
            .map(|(value, _)| value.to_literal())
            .collect();
        let validatable = self.generate_validatable_impl(&quote!(#ident), None, &quote!());
        let enumeration_tags = self.tags.generate_tags(&declaration.tags);
        let member_values = Member::resolve_values(members).map(|(value, member)| {
            let ident = member.name.to_pascal_ident();
            let name = &member.name;
            let tags = self.tags.generate_tags(&member.tags);
            let value = value.to_literal();

            quote! {
                Self::#ident => #typedef_value_ref::Member { name: #name, value: #value, tags: #tags },
            }
        });

        quote! {
            #docs
            #derives
            #[repr(u32)]
            pub enum #ident {
                #(#variants = #values,)*
            }

            impl #std_from<#ident> for u32 {
                fn from(value: #ident) -> Self {
                    value as u32
                }
            }

            impl #std_try_from<u32> for #ident {
                type Error = u32;

                fn try_from(value: u32) -> #std_result<Self, u32> {
                    #std_ok(match value {
                        #(#values => Self::#idents,)*
                        value => return #std_err(value),
                    })
                }
            }

            #validatable

            impl #typedef_metadata for #ident {
                const TAGS: &'static [#typedef_tag] = #enumeration_tags;
            }

            impl #typedef_record_key for #ident {
                #key_minor_method

                fn as_key(&self) -> &str {
                    match *self {
                        #(Self::#idents => #texts,)*
                    }
                }
            }

            impl #std_from_str for #ident {
                type Err = #typedef_member_text_error;

                fn from_str(text: &str) -> #std_result<Self, #typedef_member_text_error> {
                    #std_ok(match text {
                        #(#texts => Self::#idents,)*
                        text => return #std_err(#typedef_member_text_error::new(text, #enumeration)),
                    })
                }
            }

            impl #typedef_as_value_ref for #ident {
                fn as_value_ref(&self) -> #typedef_value_ref<'_> {
                    match *self {
                        #(#member_values)*
                    }
                }
            }
        }
    }
}
