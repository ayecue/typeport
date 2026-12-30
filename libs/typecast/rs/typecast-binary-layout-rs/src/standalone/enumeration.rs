use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{EnumerationPlan, TagWidth};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{MatchBranchTable, RustIdent, ToLiteral};

use super::StandaloneBinaryCodec;
use crate::binary::tags::TagCodec;
use crate::{BinaryTypeMapper, CodecRefTable};

impl StandaloneBinaryCodec<'_> {
    pub(super) fn generate_enumeration(
        &self,
        name: &str,
        enumeration: &EnumerationPlan<'_>,
    ) -> TokenStream2 {
        let [std_err, std_result, std_ok] = self
            .types
            .rust()
            .runtime()
            .items([STD_ERR, STD_RESULT, STD_OK]);
        let CodecRefTable {
            reader: reader_type,
            error,
            encode_failure,
            decode_failure,
            ..
        } = self.types.codec_items();
        let ty = self.types.rust().map_declared_type(name);
        let codec_ident = BinaryTypeMapper::format_codec_ident(name);
        let members = &enumeration.members;

        if enumeration.tag.constant_width() == Some(TagWidth::Zero) {
            let only = members[0].member.name.to_pascal_ident();
            let encode =
                self.generate_encode_methods(&ty, &quote!(_), &quote!(_), &quote!(#std_ok(())));
            let validated_decode = self.generate_validated_decode(&ty);
            let borrow_decode = self.generate_plain_borrow_decode(&ty);

            return quote! {
                pub struct #codec_ident;

                impl #codec_ident {
                    #encode

                    pub fn decode(_: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                        #std_ok(#ty::#only)
                    }

                    #validated_decode

                    #borrow_decode
                }
            };
        }

        let guard = members.iter().any(|plan| plan.since > 0).then(|| {
            let since_values: MatchBranchTable = members
                .iter()
                .map(|plan| {
                    let ident = plan.member.name.to_pascal_ident();
                    let since = plan.since.to_literal();

                    (quote!(#ty::#ident), quote!(#since))
                })
                .collect();

            quote! {
                let since = match value {
                    #since_values
                };
                if writer.minor() < since {
                    return #std_err(#error::Encode(#encode_failure::Unavailable));
                }
            }
        });
        let ordinal_expr = if enumeration.is_positional() {
            quote!(u32::from(*value))
        } else {
            let ordinal_branches: MatchBranchTable = members
                .iter()
                .map(|plan| {
                    let ident = plan.member.name.to_pascal_ident();
                    let ordinal = plan.ordinal.to_literal();

                    (quote!(#ty::#ident), quote!(#ordinal))
                })
                .collect();

            quote! {
                match value {
                    #ordinal_branches
                }
            }
        };
        let tag_write = TagCodec::generate_write(&enumeration.tag, &ordinal_expr);
        let encode = self.generate_encode_methods(
            &ty,
            &quote!(value),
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
                #ty::try_from(value).map_err(|value| #error::Decode(#decode_failure::UnknownMember { value, name: #name }))
            }
        } else {
            let branches = members.iter().map(|plan| {
                let ordinal = plan.ordinal.to_literal();
                let ident = plan.member.name.to_pascal_ident();

                quote!(#ordinal => #ty::#ident,)
            });

            quote! {
                #std_ok(match #tag_read {
                    #(#branches)*
                    value => return #std_err(#error::Decode(#decode_failure::UnknownMember { value, name: #name })),
                })
            }
        };
        let validated_decode = self.generate_validated_decode(&ty);
        let borrow_decode = self.generate_plain_borrow_decode(&ty);

        quote! {
            pub struct #codec_ident;

            impl #codec_ident {
                #encode

                pub fn decode(reader: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                    #decode_body
                }

                #validated_decode

                #borrow_decode
            }
        }
    }
}
