use duplex_protocol::{MessagePlan, Protocol, ResponseBodyPlan, StreamPlan};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper, Form};
use typecast_rs::runtime::TYPECAST_STRING_LAYOUT;
use typedef_rs::runtime::{
    STD_DURATION, STD_INFALLIBLE, STD_NONE, STD_OPTION, STD_SOME, TYPEDEF_VALIDATION,
};
use typedef_rs::{RustDeclarationBuilder, RustIdent, StructItem, ToLiteral};
use typedef_schema::TypeShape;

use super::ProtocolBuilder;
use super::message_field_type_mapper::MessageFieldTypeMapper;
use crate::runtime::{
    DUPLEX_INCOMING_STREAM, DUPLEX_MESSAGE, DUPLEX_MESSAGE_REQUIREMENT_TABLE, DUPLEX_NO_RESPONSE,
    DUPLEX_NOTIFICATION_MESSAGE, DUPLEX_REQUEST_MESSAGE, DUPLEX_RESPONDER, DUPLEX_STREAM_EXCHANGE,
    DUPLEX_STREAM_RESPONDER, DUPLEX_STREAM_RESPONSE, DUPLEX_VALUE_RESPONSE,
};

impl<'a> ProtocolBuilder<'a> {
    fn map_value_type(&self, shape: Option<&TypeShape<'_>>) -> TokenStream2 {
        shape.map_or_else(
            || quote!(()),
            |shape| self.type_mapper.rust().map_type(shape),
        )
    }

    fn map_failure_type(&self, plan: &MessagePlan<'_>) -> TokenStream2 {
        let std_infallible = self.type_mapper.rust().runtime().item(STD_INFALLIBLE);

        plan.failure().map_or_else(
            || quote!(#std_infallible),
            |failure| self.type_mapper.rust().map_type(failure),
        )
    }

    pub(super) fn generate_exchange(&self, plan: &MessagePlan<'_>) -> TokenStream2 {
        let [
            duplex_no_response,
            duplex_value_response,
            duplex_stream_response,
            duplex_stream_exchange,
        ] = self.type_mapper.rust().runtime().items([
            DUPLEX_NO_RESPONSE,
            DUPLEX_VALUE_RESPONSE,
            DUPLEX_STREAM_RESPONSE,
            DUPLEX_STREAM_EXCHANGE,
        ]);
        let exchange = match &plan.response {
            None => quote!(#duplex_no_response),
            Some(response) => {
                let failure = self.map_failure_type(plan);

                match &response.body {
                    ResponseBodyPlan::Value(response) => {
                        let response = self.type_mapper.rust().map_type(response);

                        quote!(#duplex_value_response<#response, #failure>)
                    }
                    ResponseBodyPlan::Stream(StreamPlan {
                        start, end, item, ..
                    }) => {
                        let (start, end, item) = (
                            self.map_value_type(start.as_ref()),
                            self.map_value_type(end.as_ref()),
                            self.type_mapper.rust().map_type(item),
                        );

                        quote!(#duplex_stream_response<#start, #end, #item, #failure>)
                    }
                }
            }
        };
        let Some(StreamPlan { end, item, .. }) = &plan.stream else {
            return exchange;
        };
        let (end, item) = (
            self.map_value_type(end.as_ref()),
            self.type_mapper.rust().map_type(item),
        );

        quote!(#duplex_stream_exchange<#end, #item, #exchange>)
    }

    /// Includes the incoming stream before the responder when the message has a request stream.
    pub(super) fn generate_responder(&self, plan: &MessagePlan<'_>) -> TokenStream2 {
        let [
            duplex_responder,
            duplex_stream_responder,
            duplex_incoming_stream,
        ] = self.type_mapper.rust().runtime().items([
            DUPLEX_RESPONDER,
            DUPLEX_STREAM_RESPONDER,
            DUPLEX_INCOMING_STREAM,
        ]);
        let responder = match &plan.response {
            None => quote!(()),
            Some(response) => {
                let failure = self.map_failure_type(plan);

                match &response.body {
                    ResponseBodyPlan::Value(response) => {
                        let response = self.type_mapper.rust().map_type(response);

                        quote!(#duplex_responder<#response, #failure>)
                    }
                    ResponseBodyPlan::Stream(StreamPlan {
                        start, end, item, ..
                    }) => {
                        let (start, end, item) = (
                            self.map_value_type(start.as_ref()),
                            self.map_value_type(end.as_ref()),
                            self.type_mapper.rust().map_type(item),
                        );

                        quote!(#duplex_stream_responder<#start, #end, #item, #failure>)
                    }
                }
            }
        };
        let Some(StreamPlan { end, item, .. }) = &plan.stream else {
            return responder;
        };
        let (end, item) = (
            self.map_value_type(end.as_ref()),
            self.type_mapper.rust().map_type(item),
        );

        quote!((#duplex_incoming_stream<#end, #item>, #responder))
    }

    pub(super) fn generate_message(&self, plan: &'a MessagePlan<'a>) -> TokenStream2 {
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

        quote! {
            #body

            #body_codec

            #reference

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

    pub(super) fn is_notification(plan: &MessagePlan<'_>) -> bool {
        plan.response.is_none() && plan.stream.is_none()
    }

    pub(super) fn has_reference(&self, plan: &MessagePlan<'_>) -> bool {
        self.reference_names
            .contains_key(plan.message.name.as_str())
    }

    pub(super) fn message_ref_type(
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

    fn generate_message_reference(&self, plan: &'a MessagePlan<'a>) -> Option<TokenStream2> {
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

    pub(super) fn generate_string_layouts(
        &self,
        shapes: &[(&str, Option<&TypeShape<'_>>)],
    ) -> TokenStream2 {
        let items = shapes.iter().filter_map(|(name, shape)| {
            let layout = self.type_mapper.string_layout((*shape)?)?;
            let layout_type = self
                .type_mapper
                .rust()
                .runtime()
                .item(TYPECAST_STRING_LAYOUT);
            let name = quote::format_ident!("{}_LAYOUT", name.to_ascii_uppercase());
            Some(quote!(const #name: &'static #layout_type = #layout;))
        });
        quote!(#(#items)*)
    }

    fn generate_requirements(&self, plan: &MessagePlan<'_>) -> TokenStream2 {
        let [
            typedef_validation,
            std_some,
            std_none,
            duplex_message_requirement_table,
        ] = self.type_mapper.rust().runtime().items([
            TYPEDEF_VALIDATION,
            STD_SOME,
            STD_NONE,
            DUPLEX_MESSAGE_REQUIREMENT_TABLE,
        ]);
        let any = || quote!(#typedef_validation::Any);
        let generate_validation = |shape: Option<&TypeShape<'_>>| {
            shape
                .filter(|shape| self.type_mapper.validation().requires(shape))
                .map(|shape| self.type_mapper.validation().generate_validation(shape))
        };
        let generate_items_validation = |stream: Option<&StreamPlan<'_>>| {
            stream
                .filter(|stream| !stream.items.is_any())
                .map(|stream| {
                    self.type_mapper
                        .validation()
                        .generate_items_validation(stream.items, &any())
                })
        };
        let response = plan.response.as_ref();
        let response_stream = response.and_then(|response| match &response.body {
            ResponseBodyPlan::Stream(stream) => Some(stream),
            ResponseBodyPlan::Value(_) => None,
        });
        let response_end = response.and_then(|response| match &response.body {
            ResponseBodyPlan::Stream(stream) => stream.end.as_ref(),
            ResponseBodyPlan::Value(value) => Some(value),
        });
        let segments = [
            (
                "message_item",
                plan.stream.as_ref().map(|stream| &stream.item),
            ),
            (
                "message_end",
                plan.stream.as_ref().and_then(|stream| stream.end.as_ref()),
            ),
            (
                "response_start",
                response_stream.and_then(|stream| stream.start.as_ref()),
            ),
            ("response_item", response_stream.map(|stream| &stream.item)),
            ("response_end", response_end),
            ("failure", plan.failure()),
        ];
        let layouts = self.generate_string_layouts(&segments);
        let mut validations = vec![
            (
                "message_items",
                generate_items_validation(plan.stream.as_ref()),
            ),
            ("response_items", generate_items_validation(response_stream)),
        ];
        validations.extend(segments.map(|(name, shape)| (name, generate_validation(shape))));
        let limit = plan.limit;
        let read_item_size =
            |stream: Option<&StreamPlan<'_>>| stream.and_then(|stream| stream.item_size);
        let (message_item_size, response_item_size) = (
            read_item_size(plan.stream.as_ref()),
            read_item_size(response_stream),
        );

        if limit == Protocol::DEFAULT_LIMIT
            && message_item_size.is_none()
            && response_item_size.is_none()
            && validations
                .iter()
                .all(|(_, validation)| validation.is_none())
        {
            return layouts;
        }

        let map_size = |size: Option<u32>| match size {
            Some(size) => {
                let size = size.to_literal();

                quote!(#std_some(#size))
            }
            None => quote!(#std_none),
        };
        let (message_item_size, response_item_size) =
            (map_size(message_item_size), map_size(response_item_size));
        let limit = limit.to_literal();
        let validations = validations.into_iter().map(|(name, validation)| {
            let name = quote::format_ident!("{}", name);
            let validation = validation.unwrap_or_else(any);

            quote!(#name: #validation)
        });

        quote! {
            #layouts
            const REQUIREMENTS: &'static #duplex_message_requirement_table = &#duplex_message_requirement_table {
                limit: #limit,
                message_item_size: #message_item_size,
                response_item_size: #response_item_size,
                #(#validations,)*
            };
        }
    }

    pub(super) fn generate_body(plan: &MessagePlan<'_>, lifetime: &TokenStream2) -> TokenStream2 {
        let ident = plan.message.name.to_pascal_ident();

        if BinaryTypeMapper::has_borrowed_fields(&plan.body) {
            quote!(#ident<#lifetime>)
        } else {
            quote!(#ident)
        }
    }
}
