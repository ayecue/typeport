use duplex_protocol::{MessagePlan, Protocol, ResponseBodyPlan, StreamPlan};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::ToLiteral;
use typedef_rs::runtime::{STD_NONE, STD_SOME, TYPEDEF_VALIDATION};
use typedef_schema::TypeShape;

use crate::protocol::ProtocolBuilder;
use crate::runtime::DUPLEX_MESSAGE_REQUIREMENT_TABLE;

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_requirements(&self, plan: &MessagePlan<'_>) -> TokenStream2 {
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
}
