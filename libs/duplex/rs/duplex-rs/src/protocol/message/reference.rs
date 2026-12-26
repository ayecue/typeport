use duplex_protocol::MessagePlan;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper, Form};

use crate::protocol::ProtocolBuilder;
use crate::runtime::{DUPLEX_NOTIFICATION_MESSAGE, DUPLEX_REQUEST_MESSAGE};

impl<'a> ProtocolBuilder<'a> {
    pub(in crate::protocol) fn is_notification(plan: &MessagePlan<'_>) -> bool {
        plan.response.is_none() && plan.stream.is_none()
    }

    pub(in crate::protocol) fn has_reference(&self, plan: &MessagePlan<'_>) -> bool {
        self.reference_names
            .contains_key(plan.message.name.as_str())
    }

    pub(in crate::protocol) fn message_ref_type(
        &self,
        plan: &MessagePlan<'_>,
        lifetime: &TokenStream2,
    ) -> TokenStream2 {
        if let Some(ident) = self.reference_names.get(plan.message.name.as_str()) {
            quote!(#ident<#lifetime>)
        } else {
            Self::generate_body(plan, &quote!('static))
        }
    }

    pub(super) fn generate_message_reference(
        &self,
        plan: &'a MessagePlan<'a>,
    ) -> Option<TokenStream2> {
        let message_trait = if Self::is_notification(plan) {
            DUPLEX_NOTIFICATION_MESSAGE
        } else if self.has_reference(plan) {
            DUPLEX_REQUEST_MESSAGE
        } else {
            return None;
        };
        let message_trait = self.type_mapper.rust().runtime().item(message_trait);

        let owned_ty = Self::generate_body(plan, &quote!('static));
        let builder = BinaryCodec::new(self.type_mapper);
        let reference = if let Some(ident) = self.reference_names.get(plan.message.name.as_str()) {
            let form = if BinaryTypeMapper::has_borrowed_fields(&plan.body) {
                Form::Reference
            } else {
                Form::Value
            };

            builder.generate_named_reference(&plan.message.name, ident, &plan.body, &owned_ty, form)
        } else {
            builder.generate_borrow_decode(&owned_ty)
        };
        let ty = Self::generate_body(plan, &quote!('_));
        let reference_type = self.message_ref_type(plan, &quote!('a));

        Some(quote! {
            #reference

            impl #message_trait for #ty {
                type Ref<'a> = #reference_type;
            }
        })
    }
}
