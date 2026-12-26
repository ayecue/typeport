use duplex_protocol::{Flavour, HealthCheckSetting};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::ToLiteral;
use typedef_rs::runtime::{STD_DURATION, STD_NONE, STD_SOME};

use crate::protocol::ProtocolBuilder;
use crate::runtime::{DUPLEX_HEALTH_CHECK, DUPLEX_HEALTH_CHECK_SETTING, DUPLEX_TRANSPORT_FLAVOUR};

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_flavour(&self, flavour: &Flavour) -> TokenStream2 {
        let [
            std_none,
            std_some,
            duplex_health_check_setting,
            std_duration,
            duplex_health_check,
            duplex_transport_flavour,
        ] = self.type_mapper.rust().runtime().items([
            STD_NONE,
            STD_SOME,
            DUPLEX_HEALTH_CHECK_SETTING,
            STD_DURATION,
            DUPLEX_HEALTH_CHECK,
            DUPLEX_TRANSPORT_FLAVOUR,
        ]);
        let transport = &flavour.transport;
        let health_check = match flavour.health_check {
            None => quote!(#std_none),
            Some(HealthCheckSetting::Off) => {
                quote!(#std_some(#duplex_health_check_setting::Off))
            }
            Some(HealthCheckSetting::On {
                interval,
                unhealthy_threshold,
                close_threshold,
            }) => {
                let interval = interval.map(|interval| {
                    let interval = u64::from(interval).to_literal();

                    quote!(interval: #std_duration::from_millis(#interval),)
                });
                let unhealthy_threshold = unhealthy_threshold.map(|threshold| {
                    let threshold = (threshold as usize).to_literal();

                    quote!(unhealthy_threshold: #threshold,)
                });
                let close_threshold = close_threshold.map(|threshold| {
                    let threshold = (threshold as usize).to_literal();

                    quote!(close_threshold: #threshold,)
                });

                quote! {
                    #std_some(#duplex_health_check_setting::On(#duplex_health_check {
                        #interval #unhealthy_threshold #close_threshold
                        ..#duplex_health_check::DEFAULT
                    }))
                }
            }
        };
        let stream_window = match flavour.stream_window {
            Some(window) => {
                let window = window.to_literal();

                quote!(#std_some(#window))
            }
            None => quote!(#std_none),
        };
        let timeout = match flavour.timeout {
            Some(timeout) => {
                let timeout = u64::from(timeout).to_literal();

                quote!(#std_some(#std_duration::from_millis(#timeout)))
            }
            None => quote!(#std_none),
        };
        let max_message = match flavour.max_message {
            Some(max) => {
                let max = max.to_literal();

                quote!(#std_some(#max))
            }
            None => quote!(#std_none),
        };

        quote! {
            #duplex_transport_flavour {
                transport_name: #transport,
                health_check: #health_check,
                stream_window: #stream_window,
                timeout: #timeout,
                max_message: #max_message,
            }
        }
    }
}
