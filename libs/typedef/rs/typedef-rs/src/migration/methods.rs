use proc_macro2::TokenStream;
use quote::quote;
use typedef_schema::{
    ConversionKind, Field, Payload, PayloadConversion, PresenceKind, TypeConversion, TypeKind,
    Variant,
};

use super::RustMigrationBuilder;
use crate::runtime::{STD_ERR, STD_NONE, STD_OK, STD_RESULT, STD_SOME};
use crate::type_mapper::names::RustIdent;

impl<'s> RustMigrationBuilder<'s> {
    #[must_use]
    pub fn generate_methods(&self, conversions: &[TypeConversion<'s>]) -> Vec<TokenStream> {
        conversions
            .iter()
            .flat_map(|conversion| self.generate_methods_for_conversion(conversion))
            .collect()
    }

    fn generate_methods_for_conversion(&self, conversion: &TypeConversion<'s>) -> Vec<TokenStream> {
        let mut methods = vec![self.generate_method(conversion)];

        if conversion.kind == ConversionKind::Automatic {
            methods.extend(self.generate_field_hook_signatures(conversion));
        }

        methods
    }

    fn generate_field_hook_signatures(&self, conversion: &TypeConversion<'s>) -> Vec<TokenStream> {
        let std_result = self.runtime.item(STD_RESULT);
        let error = self.generate_error_type();
        let direction = conversion.direction;
        let migration = self.migration();
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let source_types = self.resolve_source_types(direction);
        let target_types = self.resolve_target_types(direction);
        let from_type = source_types.map_declared_type(&conversion.from.name);
        let docs = quote! {
            /// # Errors
            ///
            /// Fails when the field value cannot be migrated.
        };
        let mut hooks = Vec::new();

        match (&conversion.from.kind, &conversion.to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let to_fields = target.resolve_struct_fields(conversion.to);

                for field in self.collect_manual_fields(direction, &conversion.to.name, &to_fields)
                {
                    let hook = Self::to_field_method_ident(
                        direction,
                        &conversion.newer().name,
                        &field.name,
                    );
                    let field_ty = target_types.map_field(field);

                    hooks.push(quote! {
                        #docs
                        fn #hook(&self, value: &#from_type) -> #std_result<#field_ty, #error>;
                    });
                }
            }
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                for variant in from_variants {
                    let pair = migration
                        .find_item_pair(direction, &conversion.from.name, variant, to_variants)
                        .expect("an automatic conversion pairs every variant");
                    let Payload::Fields(to_fields) = &pair.payload else {
                        continue;
                    };
                    let to_field_refs: Vec<&'s Field> = to_fields.iter().collect();
                    let to_path = format!("{}.{}", conversion.to.name, pair.name);
                    let hook_path = format!("{}.{}", conversion.newer().name, pair.name);
                    let manual_fields =
                        self.collect_manual_fields(direction, &to_path, &to_field_refs);

                    if manual_fields.is_empty() {
                        continue;
                    }

                    let params: Vec<TokenStream> = match &variant.payload {
                        Payload::Unit => Vec::new(),
                        Payload::Value(from_ty) => {
                            let shape = source.resolve_shape(from_ty);
                            let ty = source_types.map_type(&shape);

                            vec![quote!(value: &#ty)]
                        }
                        Payload::Fields(from_fields) => from_fields
                            .iter()
                            .map(|f| {
                                let ident = f.name.to_snake_ident();
                                let ty = source_types.map_field(f);

                                quote!(#ident: &#ty)
                            })
                            .collect(),
                    };

                    for field in manual_fields {
                        let hook = Self::to_field_method_ident(direction, &hook_path, &field.name);
                        let field_ty = target_types.map_field(field);

                        hooks.push(quote! {
                            #docs
                            fn #hook(&self, #(#params),*) -> #std_result<#field_ty, #error>;
                        });
                    }
                }
            }
            _ => {}
        }

        hooks
    }

    fn generate_method(&self, conversion: &TypeConversion<'s>) -> TokenStream {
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

    fn generate_body(&self, conversion: &TypeConversion<'s>) -> (TokenStream, TokenStream) {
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
                let to_fields = target.resolve_struct_fields(conversion.to);
                let manual_fields =
                    self.collect_manual_fields(direction, &conversion.to.name, &to_fields);
                let hook_bindings: Vec<TokenStream> = manual_fields
                    .iter()
                    .map(|field| {
                        let ident = field.name.to_snake_ident();
                        let hook = Self::to_field_method_ident(
                            direction,
                            &conversion.newer().name,
                            &field.name,
                        );

                        quote!(let #ident = self.#hook(&value)?;)
                    })
                    .collect();
                let fields = self.convert_fields(
                    direction,
                    &from_fields,
                    (&conversion.to.name, &to_fields),
                    &|field| quote!(value.#field),
                    false,
                );
                let parameter = if from_fields.is_empty() && manual_fields.is_empty() {
                    quote!(_value)
                } else {
                    quote!(value)
                };

                (
                    parameter,
                    quote! {
                        #(#hook_bindings)*
                        #std_ok(#to_type { #fields })
                    },
                )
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
        conversion: &TypeConversion<'s>,
        from: &'s Variant,
        to: &'s Variant,
    ) -> TokenStream {
        let [std_none, std_some] = self.runtime.items([STD_NONE, STD_SOME]);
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
        let to_path = format!("{}.{}", conversion.to.name, to.name);
        let hook_path = format!("{}.{}", conversion.newer().name, to.name);
        let payload_conversion = migration
            .resolve_payload_conversion(
                direction,
                (&conversion.from.name, from),
                (&conversion.to.name, to),
            )
            .expect("an automatic union conversion has a valid payload conversion");

        match payload_conversion {
            PayloadConversion::UnitToUnit => {
                quote!(#from_type::#from_variant => #to_type::#to_variant,)
            }
            PayloadConversion::ValueToValue => {
                let (Payload::Value(from_value), Payload::Value(to_value)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let value = self.convert(
                    direction,
                    &source.resolve_shape(from_value),
                    &target.resolve_shape(to_value),
                    &quote!(value),
                    false,
                );

                quote!(#from_type::#from_variant(value) => #to_type::#to_variant(#value),)
            }
            PayloadConversion::FieldsToFields => {
                let (Payload::Fields(from_fields), Payload::Fields(to_fields)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let from_fields: Vec<&'s Field> = from_fields.iter().collect();
                let to_fields: Vec<&'s Field> = to_fields.iter().collect();
                let manual_fields = self.collect_manual_fields(direction, &to_path, &to_fields);
                let read_fields = if manual_fields.is_empty() {
                    self.collect_read_fields(direction, &from_fields, (&to_path, &to_fields))
                } else {
                    from_fields.clone()
                };
                let remainder = (read_fields.len() < from_fields.len()).then(|| quote!(..));
                let bindings: Vec<syn::Ident> = read_fields
                    .iter()
                    .map(|field| field.name.to_snake_ident())
                    .collect();
                let hook_bindings: Vec<TokenStream> = manual_fields
                    .iter()
                    .map(|field| {
                        let ident = field.name.to_snake_ident();
                        let hook = Self::to_field_method_ident(direction, &hook_path, &field.name);
                        let args = from_fields.iter().map(|f| {
                            let arg = f.name.to_snake_ident();

                            quote!(&#arg)
                        });

                        quote!(let #ident = self.#hook(#(#args),*)?;)
                    })
                    .collect();
                let fields = self.convert_fields(
                    direction,
                    &from_fields,
                    (&to_path, &to_fields),
                    &|field| quote!(#field),
                    false,
                );

                if hook_bindings.is_empty() {
                    quote!(#from_type::#from_variant { #(#bindings,)* #remainder } => #to_type::#to_variant { #fields },)
                } else {
                    quote!(#from_type::#from_variant { #(#bindings,)* #remainder } => { #(#hook_bindings)* #to_type::#to_variant { #fields } })
                }
            }
            PayloadConversion::UnitToFields => {
                let Payload::Fields(to_fields) = &to.payload else {
                    unreachable!();
                };
                let to_fields: Vec<&'s Field> = to_fields.iter().collect();
                let manual_fields = self.collect_manual_fields(direction, &to_path, &to_fields);
                let hook_bindings: Vec<TokenStream> = manual_fields
                    .iter()
                    .map(|field| {
                        let ident = field.name.to_snake_ident();
                        let hook = Self::to_field_method_ident(direction, &hook_path, &field.name);

                        quote!(let #ident = self.#hook()?;)
                    })
                    .collect();
                let fields = self.convert_fields(
                    direction,
                    &[],
                    (&to_path, &to_fields),
                    &|f| quote!(#f),
                    false,
                );

                if hook_bindings.is_empty() {
                    quote!(#from_type::#from_variant => #to_type::#to_variant { #fields },)
                } else {
                    quote!(#from_type::#from_variant => { #(#hook_bindings)* #to_type::#to_variant { #fields } })
                }
            }
            PayloadConversion::FieldsToUnit => {
                quote!(#from_type::#from_variant { .. } => #to_type::#to_variant,)
            }
            PayloadConversion::ValueToFields { field_name } => {
                let (Payload::Value(from_value), Payload::Fields(to_fields)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let to_fields: Vec<&'s Field> = to_fields.iter().collect();
                let rules = migration.rules().find_rule_set(direction);
                let manual_fields = self.collect_manual_fields(direction, &to_path, &to_fields);
                let hook_bindings: Vec<TokenStream> = manual_fields
                    .iter()
                    .map(|field| {
                        let ident = field.name.to_snake_ident();
                        let hook = Self::to_field_method_ident(direction, &hook_path, &field.name);

                        quote!(let #ident = self.#hook(&value)?;)
                    })
                    .collect();
                let from_shape = source.resolve_shape(from_value);
                let target_types = self.resolve_target_types(direction);
                let field_inits = to_fields.iter().map(|field| {
                    let ident = field.name.to_snake_ident();

                    if field.name == field_name {
                        let to_inner = target.resolve_shape(field.ty.non_null());
                        let converted =
                            self.convert(direction, &from_shape, &to_inner, &quote!(value), false);
                        let wrapped = match PresenceKind::of(field) {
                            PresenceKind::Required => converted,
                            PresenceKind::Optional | PresenceKind::Nullable => {
                                quote!(#std_some(#converted))
                            }
                            PresenceKind::OptionalNullable => {
                                quote!(#std_some(#std_some(#converted)))
                            }
                        };

                        quote!(#ident: #wrapped,)
                    } else if rules.is_field_manual(&format!("{to_path}.{}", field.name)) {
                        quote!(#ident,)
                    } else {
                        let value = match rules.find_fill(&format!("{to_path}.{}", field.name)) {
                            Some(typedef_schema::FillSource::Constant(literal)) => {
                                let resolved = target
                                    .resolve_value(literal, &field.ty)
                                    .expect("fill literal is valid");
                                let mapped = target_types.map_field_value(
                                    &resolved,
                                    &target.resolve_shape(&field.ty),
                                    false,
                                );

                                if field.optional {
                                    quote!(#std_some(#mapped))
                                } else {
                                    mapped
                                }
                            }
                            _ => match target.resolve_default(field) {
                                Some(default) => target_types.map_field_value(
                                    &default,
                                    &target.resolve_shape(&field.ty),
                                    false,
                                ),
                                None => quote!(#std_none),
                            },
                        };

                        quote!(#ident: #value,)
                    }
                });

                if hook_bindings.is_empty() {
                    quote!(#from_type::#from_variant(value) => #to_type::#to_variant { #(#field_inits)* },)
                } else {
                    quote!(#from_type::#from_variant(value) => { #(#hook_bindings)* #to_type::#to_variant { #(#field_inits)* } })
                }
            }
            PayloadConversion::FieldsToValue { field_name } => {
                let (Payload::Fields(from_fields), Payload::Value(to_value)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let chosen = from_fields
                    .iter()
                    .find(|f| f.name == field_name)
                    .expect("chosen field exists");
                let chosen_ident = chosen.name.to_snake_ident();
                let remainder = (from_fields.len() > 1).then(|| quote!(..));
                let from_shape = source.resolve_shape(&chosen.ty);
                let to_shape = target.resolve_shape(to_value);
                let converted = if chosen.optional {
                    let std_err = self.runtime.item(STD_ERR);
                    let error = self.generate_error_type();
                    let inner = self.convert(
                        direction,
                        &source.resolve_shape(chosen.ty.non_null()),
                        &to_shape,
                        &quote!(item),
                        false,
                    );
                    let msg = format!("missing required field `{}`", chosen.name);

                    quote! {
                        match #chosen_ident {
                            #std_some(item) => #inner,
                            #std_none => return #std_err(#error::new(#msg)),
                        }
                    }
                } else {
                    self.convert(
                        direction,
                        &from_shape,
                        &to_shape,
                        &quote!(#chosen_ident),
                        false,
                    )
                };

                quote!(#from_type::#from_variant { #chosen_ident, #remainder } => #to_type::#to_variant(#converted),)
            }
        }
    }
}
