use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{MatchBranchTable, RustIdent, ToLiteral};
use typedef_schema::{Member, TypeDeclaration};

use super::JsonCodec;
use crate::runtime::{
    JSON, JSON_DECODE_FAILURE, JSON_ENCODE_FAILURE, JSON_ERROR, JSON_KEY, JSON_READER, JSON_WRITER,
};

impl JsonCodec<'_> {
    pub(super) fn generate_enumeration(
        &self,
        declaration: &TypeDeclaration,
        members: &[Member],
    ) -> TokenStream2 {
        let [
            std_err,
            json_error,
            json_encode_failure,
            typecast_encode,
            json,
            json_writer,
            std_result,
            std_ok,
            json_key,
            json_decode_failure,
            typecast_decode,
            json_reader,
        ] = self.rust.runtime().items([
            STD_ERR,
            JSON_ERROR,
            JSON_ENCODE_FAILURE,
            TYPECAST_ENCODE,
            JSON,
            JSON_WRITER,
            STD_RESULT,
            STD_OK,
            JSON_KEY,
            JSON_DECODE_FAILURE,
            TYPECAST_DECODE,
            JSON_READER,
        ]);
        let name = &declaration.name;
        let ident = name.to_pascal_ident();
        let idents: Vec<_> = members
            .iter()
            .map(|member| member.name.to_pascal_ident())
            .collect();
        let keys: Vec<_> = members
            .iter()
            .map(|member| declaration.to_item_text(&member.name))
            .collect();
        let guard = members
            .iter()
            .any(|member| self.additions.resolve_member_minor(member) > 0)
            .then(|| {
                let since_values: MatchBranchTable = members
                    .iter()
                    .zip(&idents)
                    .map(|(member, ident)| {
                        let since = self.additions.resolve_member_minor(member).to_literal();

                        (quote!(Self::#ident), quote!(#since))
                    })
                    .collect();

                quote! {
                    let since = match self {
                        #since_values
                    };
                    if writer.minor() < since {
                        return #std_err(#json_error::Encode(#json_encode_failure::Unavailable));
                    }
                }
            });
        let validated_decode = self.generate_validated_decode(&ident);

        quote! {
            impl #typecast_encode<#json> for #ident {
                fn encode(&self, writer: &mut #json_writer) -> #std_result<(), #json_error> {
                    #guard
                    writer.write_string(match self {
                        #(Self::#idents => #keys,)*
                    });
                    #std_ok(())
                }
            }

            impl #json_key for #ident {
                fn decode_key(key: &str) -> #std_result<Self, #json_decode_failure> {
                    #std_ok(match key {
                        #(#keys => Self::#idents,)*
                        member => {
                            return #std_err(#json_decode_failure::UnknownMember {
                                member: member.to_owned(),
                                name: #name,
                                members: &[#(#keys),*],
                            });
                        }
                    })
                }
            }

            impl #typecast_decode<#json> for #ident {
                fn decode(reader: &mut #json_reader<'_>) -> #std_result<Self, #json_error> {
                    let text = reader.read_str()?;

                    #json_key::decode_key(&text).map_err(|failure| reader.fail(failure))
                }
            }

            #validated_decode
        }
    }
}
