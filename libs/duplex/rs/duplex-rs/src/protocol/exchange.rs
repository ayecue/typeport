use duplex_protocol::{MessagePlan, ResponseBodyPlan, StreamPlan};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::STD_INFALLIBLE;
use typedef_schema::TypeShape;

use super::ProtocolBuilder;
use crate::runtime::{
    DUPLEX_INCOMING_STREAM, DUPLEX_NO_RESPONSE, DUPLEX_RESPONDER, DUPLEX_STREAM_EXCHANGE,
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
}
