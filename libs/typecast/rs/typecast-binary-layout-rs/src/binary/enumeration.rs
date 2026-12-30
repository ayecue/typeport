use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{EnumerationPlan, TagWidth};
use typecast_rs::runtime::{TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{MatchBranchTable, RustIdent, ToLiteral};

use super::BinaryCodec;
use super::tags::TagCodec;
use crate::CodecRefTable;

impl BinaryCodec<'_> {
    pub(super) fn generate_enumeration(
        &self,
        name: &str,
        enumeration: &EnumerationPlan<'_>,
    ) -> TokenStream2 {
        let [
            std_err,
            typecast_encode,
            std_result,
            std_ok,
            typecast_decode,
        ] = self.types.rust().runtime().items([
            STD_ERR,
            TYPECAST_ENCODE,
            STD_RESULT,
            STD_OK,
            TYPECAST_DECODE,
        ]);
        let CodecRefTable {
            codec,
            reader: reader_type,
            error,
            encode_failure,
            decode_failure,
            ..
        } = self.types.codec_items();
        let ident = name.to_pascal_ident();
        let members = &enumeration.members;

        if enumeration.tag.constant_width() == Some(TagWidth::Zero) {
            let only = members[0].member.name.to_pascal_ident();
            let encoder = self.generate_encoder(&quote!(_), &quote!(#std_ok(())));
            let validated_decode = self.generate_validated_decode(&quote!(#ident), None);

            return quote! {
                impl #typecast_encode<#codec> for #ident {
                    #encoder
                }

                impl #typecast_decode<#codec> for #ident {
                    fn decode(_: &mut #reader_type<'_>) -> #std_result<Self, #error> {
                        #std_ok(Self::#only)
                    }
                }

                #validated_decode
            };
        }

        let guard = members.iter().any(|plan| plan.since > 0).then(|| {
            let since_values: MatchBranchTable = members
                .iter()
                .map(|plan| {
                    let ident = plan.member.name.to_pascal_ident();
                    let since = plan.since.to_literal();

                    (quote!(Self::#ident), quote!(#since))
                })
                .collect();

            quote! {
                let since = match self {
                    #since_values
                };
                if writer.minor() < since {
                    return #std_err(#error::Encode(#encode_failure::Unavailable));
                }
            }
        });

        let ordinal_expr = if enumeration.is_positional() {
            quote!(u32::from(*self))
        } else {
            let ordinal_branches: MatchBranchTable = members
                .iter()
                .map(|plan| {
                    let ident = plan.member.name.to_pascal_ident();
                    let ordinal = plan.ordinal.to_literal();

                    (quote!(Self::#ident), quote!(#ordinal))
                })
                .collect();

            quote! {
                match self {
                    #ordinal_branches
                }
            }
        };
        let tag_write = TagCodec::generate_write(&enumeration.tag, &ordinal_expr);
        let encoder = self.generate_encoder(
            &quote!(writer),
            &quote! {
                #guard
                #tag_write
                #std_ok(())
            },
        );
        let tag_read = TagCodec::generate_read(&enumeration.tag);
        let decode_body = if enumeration.is_positional() {
            quote! {
                let value = #tag_read;
                Self::try_from(value).map_err(|value| #error::Decode(#decode_failure::UnknownMember { value, name: #name }))
            }
        } else {
            let branches = members.iter().map(|plan| {
                let ordinal = plan.ordinal.to_literal();
                let ident = plan.member.name.to_pascal_ident();

                quote!(#ordinal => Self::#ident,)
            });

            quote! {
                #std_ok(match #tag_read {
                    #(#branches)*
                    value => return #std_err(#error::Decode(#decode_failure::UnknownMember { value, name: #name })),
                })
            }
        };
        let validated_decode = self.generate_validated_decode(&quote!(#ident), None);

        quote! {
            impl #typecast_encode<#codec> for #ident {
                #encoder
            }

            impl #typecast_decode<#codec> for #ident {
                fn decode(reader: &mut #reader_type<'_>) -> #std_result<Self, #error> {
                    #decode_body
                }
            }

            #validated_decode
        }
    }
}
