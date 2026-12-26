use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::MemberPlan;
use typecast_rs::runtime::{TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{MatchBranchTable, RustIdent, ToLiteral};

use super::BinaryCodec;
use crate::CodecRefTable;

impl BinaryCodec<'_> {
    pub(super) fn generate_enumeration(
        &self,
        name: &str,
        members: &[MemberPlan<'_>],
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
        let encoder = self.generate_encoder(
            &quote!(writer),
            &quote! {
                #guard
                writer.write_u32(u32::from(*self));
                #std_ok(())
            },
        );
        let validated_decode = self.generate_validated_decode(&quote!(#ident), None);

        quote! {
            impl #typecast_encode<#codec> for #ident {
                #encoder
            }

            impl #typecast_decode<#codec> for #ident {
                fn decode(reader: &mut #reader_type<'_>) -> #std_result<Self, #error> {
                    let value = reader.read_u32()?;
                    Self::try_from(value).map_err(|value| #error::Decode(#decode_failure::UnknownMember { value, name: #name }))
                }
            }

            #validated_decode
        }
    }
}
