use duplex_protocol::MessagePlan;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper};
use typedef_rs::runtime::{STD_DURATION, STD_OPTION, STD_SOME};
use typedef_rs::{RustDeclarationBuilder, RustIdent, StructItem, ToLiteral};

use super::fields::MessageFieldTypeMapper;
use crate::protocol::ProtocolBuilder;
use crate::runtime::{DUPLEX_MESSAGE, DUPLEX_SNAPSHOT_MESSAGE};

impl<'a> ProtocolBuilder<'a> {
    pub(in crate::protocol) fn generate_message(&self, plan: &'a MessagePlan<'a>) -> TokenStream2 {
        let [std_option, std_duration, std_some, duplex_message] = self
            .type_mapper
            .rust()
            .runtime()
            .items([STD_OPTION, STD_DURATION, STD_SOME, DUPLEX_MESSAGE]);
        let message = plan.message;
        let field_types = MessageFieldTypeMapper::new(self.type_mapper, &plan.body);
        let body =
            RustDeclarationBuilder::new(self.type_mapper.rust(), self.type_mapper.validation())
                .generate_structure(
                    &StructItem {
                        docs: &message.docs,
                        tags: &message.tags,
                        name: &message.name,
                        fields: message.fields.iter().collect(),
                    },
                    &field_types,
                );
        let body_codec = BinaryCodec::new(self.type_mapper).generate_structure(
            &Self::generate_body(plan, &quote!('a)),
            field_types.lifetime.as_ref(),
            &plan.body,
            field_types.form(),
        );
        let ty = Self::generate_body(plan, &quote!('_));
        let id = plan.id.to_literal();
        let added_minor = plan.added_minor.to_literal();
        let sender = plan.sender.name.to_pascal_ident();
        let exchange = self.generate_exchange(plan);
        let timeout = message.timeout.map(|timeout| {
            let timeout = u64::from(timeout).to_literal();

            quote! {
                const TIMEOUT: #std_option<#std_duration> =
                    #std_some(#std_duration::from_millis(#timeout));
            }
        });
        let requirements = self.generate_requirements(plan);
        let reference = self.generate_message_reference(plan);
        let snapshot = message.snapshot_key().map(|field| {
            let snapshot_message = self
                .type_mapper
                .rust()
                .runtime()
                .item(DUPLEX_SNAPSHOT_MESSAGE);
            let key = field.name.to_snake_ident();

            quote! {
                impl #snapshot_message for #ty {
                    fn snapshot_key(&self) -> u32 {
                        self.#key
                    }
                }
            }
        });

        quote! {
            #body

            #body_codec

            #reference
            #snapshot

            impl #duplex_message for #ty {
                const ID: u32 = #id;
                const SINCE: u16 = #added_minor;
                #timeout
                #requirements
                type Sender = #sender;
                type Exchange = #exchange;
            }
        }
    }

    pub(in crate::protocol) fn generate_body(
        plan: &MessagePlan<'_>,
        lifetime: &TokenStream2,
    ) -> TokenStream2 {
        let ident = plan.message.name.to_pascal_ident();

        if BinaryTypeMapper::has_borrowed_fields(&plan.body) {
            quote!(#ident<#lifetime>)
        } else {
            quote!(#ident)
        }
    }
}
