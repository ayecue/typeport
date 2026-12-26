use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::MemberPlan;
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{MatchBranchTable, RustIdent, ToLiteral};

use super::StandaloneBinaryCodec;
use crate::{BinaryTypeMapper, CodecRefTable};

impl StandaloneBinaryCodec<'_> {
    pub(super) fn generate_enumeration(
        &self,
        name: &str,
        members: &[MemberPlan<'_>],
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
        let encode = self.generate_encode_methods(
            &ty,
            &quote!(value),
            &quote!(writer),
            &quote! {
                #guard
                writer.write_u32(u32::from(*value));
                #std_ok(())
            },
        );
        let validated_decode = self.generate_validated_decode(&ty);
        let borrow_decode = self.generate_plain_borrow_decode(&ty);

        quote! {
            pub struct #codec_ident;

            impl #codec_ident {
                #encode

                pub fn decode(reader: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                    let value = reader.read_u32()?;
                    #ty::try_from(value).map_err(|value| #error::Decode(#decode_failure::UnknownMember { value, name: #name }))
                }

                #validated_decode

                #borrow_decode
            }
        }
    }
}
