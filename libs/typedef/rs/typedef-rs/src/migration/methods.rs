use proc_macro2::TokenStream;
use quote::quote;
use typedef_schema::{ConversionKind, Payload, TypeConversion, TypeKind, Variant};

use super::RustMigrationBuilder;
use crate::runtime::{STD_ERR, STD_OK, STD_RESULT};
use crate::type_mapper::names::RustIdent;

impl RustMigrationBuilder<'_> {
    #[must_use]
    pub fn generate_methods(&self, conversions: &[TypeConversion<'_>]) -> Vec<TokenStream> {
        conversions
            .iter()
            .map(|conversion| self.generate_method(conversion))
            .collect()
    }

    fn generate_method(&self, conversion: &TypeConversion<'_>) -> TokenStream {
        let [std_result, std_err] = self.runtime.items([STD_RESULT, STD_ERR]);
        let direction = conversion.direction;
        let method = Self::to_method_ident(direction, &conversion.newer().name);
        let from_type = self
            .resolve_source_types(direction)
            .map_declared_type(&conversion.from.name);
        let to_type = self
            .resolve_target_types(direction)
            .map_declared_type(&conversion.to.name);
        let error = self.generate_error_type();
        let docs = quote! {
            /// # Errors
            ///
            /// Fails when the value has no counterpart in the target version.
        };

        match conversion.kind {
            ConversionKind::Automatic => {}
            ConversionKind::Manual => {
                return quote! {
                    #docs
                    fn #method(&self, value: #from_type) -> #std_result<#to_type, #error>;
                };
            }
            ConversionKind::Unavailable => {
                let description = format!(
                    "`{}` doesn't convert {}",
                    conversion.from.name,
                    direction.prefix()
                );

                return quote! {
                    #docs
                    fn #method(&self, _value: #from_type) -> #std_result<#to_type, #error> {
                        #std_err(#error::new(#description))
                    }
                };
            }
        }

        let (parameter, body) = self.generate_body(conversion);

        quote! {
            #docs
            fn #method(&self, #parameter: #from_type) -> #std_result<#to_type, #error> {
                #body
            }
        }
    }

    fn generate_body(&self, conversion: &TypeConversion<'_>) -> (TokenStream, TokenStream) {
        let std_ok = self.runtime.item(STD_OK);
        let direction = conversion.direction;
        let migration = self.migration();
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let from_type = self
            .resolve_source_types(direction)
            .map_declared_type(&conversion.from.name);
        let to_type = self
            .resolve_target_types(direction)
            .map_declared_type(&conversion.to.name);

        match (&conversion.from.kind, &conversion.to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let from_fields = source.resolve_struct_fields(conversion.from);
                let fields = self.convert_fields(
                    direction,
                    &from_fields,
                    (
                        &conversion.to.name,
                        &target.resolve_struct_fields(conversion.to),
                    ),
                    &|field| quote!(value.#field),
                    false,
                );
                let parameter = if from_fields.is_empty() {
                    quote!(_value)
                } else {
                    quote!(value)
                };

                (parameter, quote!(#std_ok(#to_type { #fields })))
            }
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                let cases = from_variants.iter().map(|variant| {
                    let pair = migration
                        .find_item_pair(direction, &conversion.from.name, variant, to_variants)
                        .expect("an automatic conversion pairs every variant");

                    self.generate_variant_case(conversion, variant, pair)
                });

                (quote!(value), quote!(#std_ok(match value { #(#cases)* })))
            }
            (TypeKind::Enumeration(from_members), TypeKind::Enumeration(to_members)) => {
                let cases = from_members.iter().map(|member| {
                    let pair = migration
                        .find_item_pair(direction, &conversion.from.name, member, to_members)
                        .expect("an automatic conversion pairs every member");
                    let (from_member, to_member) =
                        (member.name.to_pascal_ident(), pair.name.to_pascal_ident());

                    quote!(#from_type::#from_member => #to_type::#to_member,)
                });

                (quote!(value), quote!(#std_ok(match value { #(#cases)* })))
            }
            _ => unreachable!("an automatic conversion converts a type to one of its kind"),
        }
    }

    fn generate_variant_case(
        &self,
        conversion: &TypeConversion<'_>,
        from: &Variant,
        to: &Variant,
    ) -> TokenStream {
        let direction = conversion.direction;
        let migration = self.migration();
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let from_type = self
            .resolve_source_types(direction)
            .map_declared_type(&conversion.from.name);
        let to_type = self
            .resolve_target_types(direction)
            .map_declared_type(&conversion.to.name);
        let (from_variant, to_variant) = (from.name.to_pascal_ident(), to.name.to_pascal_ident());

        match (&from.payload, &to.payload) {
            (Payload::Value(from_value), Payload::Value(to_value)) => {
                let value = self.convert(
                    direction,
                    &source.resolve_shape(from_value),
                    &target.resolve_shape(to_value),
                    &quote!(value),
                    false,
                );

                quote!(#from_type::#from_variant(value) => #to_type::#to_variant(#value),)
            }
            (Payload::Fields(from_fields), Payload::Fields(to_fields)) => {
                let from_fields: Vec<_> = from_fields.iter().collect();
                let to_fields: Vec<_> = to_fields.iter().collect();
                let to_path = format!("{}.{}", conversion.to.name, to.name);
                let read_fields =
                    self.collect_read_fields(direction, &from_fields, (&to_path, &to_fields));
                let remainder = (read_fields.len() < from_fields.len()).then(|| quote!(..));
                let bindings = read_fields.iter().map(|field| field.name.to_snake_ident());
                let fields = self.convert_fields(
                    direction,
                    &from_fields,
                    (&to_path, &to_fields),
                    &|field| quote!(#field),
                    false,
                );

                quote!(#from_type::#from_variant { #(#bindings,)* #remainder } => #to_type::#to_variant { #fields },)
            }
            _ => quote!(#from_type::#from_variant => #to_type::#to_variant,),
        }
    }
}
