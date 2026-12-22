use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Ident;
use typecast_binary_layout::{Bit, FieldPlan, FieldValue, FieldsPlan};
use typecast_rs::runtime::TYPECAST_ENCODE;
use typedef_rs::runtime::{STD_NONE, STD_SOME};
use typedef_rs::{ElseBranch, MatchBranchTable, RustDeclarationBuilder, RustIdent, ToLiteral};
use typedef_schema::{Field, FillSource};

use crate::type_mapper::{BinaryTypeMapper, Form};

/// How a codec reaches a field's value.
#[derive(Clone)]
pub enum FieldAccess {
    /// A place the codec borrows, such as `self.length`.
    Place(TokenStream2),
    /// A variable that already refers to the value, such as a binding of a variant's field.
    Reference(TokenStream2),
}

impl FieldAccess {
    fn generate_reference(&self) -> TokenStream2 {
        match self {
            Self::Place(place) => quote!(&#place),
            Self::Reference(reference) => reference.clone(),
        }
    }

    fn generate_value(&self) -> TokenStream2 {
        match self {
            Self::Place(place) => place.clone(),
            Self::Reference(reference) => quote!(*#reference),
        }
    }

    /// The receiver of a method call, which borrows it.
    fn generate_receiver(&self) -> TokenStream2 {
        match self {
            Self::Place(expression) | Self::Reference(expression) => expression.clone(),
        }
    }
}

pub struct FieldsCodec<'a> {
    types: &'a BinaryTypeMapper<'a>,
    plan: &'a FieldsPlan<'a>,
    form: Form,
}

impl<'a> FieldsCodec<'a> {
    pub fn new(types: &'a BinaryTypeMapper<'a>, plan: &'a FieldsPlan<'a>, form: Form) -> Self {
        Self { types, plan, form }
    }

    pub fn generate_write(&self, access: impl Fn(&Field) -> FieldAccess) -> TokenStream2 {
        let blocks = self.plan.blocks.iter().map(|block| {
            let flags = if block.flags.is_empty() {
                TokenStream2::new()
            } else {
                let units = self.types.codec().generate_flag_units(block.flags.len());
                let write_flags = self.types.codec().generate_flags_write();
                let sets = block
                    .fields
                    .iter()
                    .map(|field| self.generate_flag_assignments(field, &access(field.field)));

                quote! {
                    #units
                    #(#sets)*
                    #write_flags
                }
            };
            let values = block
                .fields
                .iter()
                .map(|field| self.generate_value_write(field, &access(field.field)));
            let body_tokens = quote! {
                #flags
                #(#values)*
            };

            match block.since {
                0 => body_tokens,
                since => {
                    let since = since.to_literal();

                    quote! {
                        if writer.minor() >= #since {
                            #body_tokens
                        }
                    }
                }
            }
        });

        quote! { #(#blocks)* }
    }

    pub fn generate_read(&self) -> TokenStream2 {
        let blocks = self.plan.blocks.iter().map(|block| {
            let flags = if block.flags.is_empty() {
                TokenStream2::new()
            } else {
                let masks = block
                    .flags
                    .iter()
                    .map(|mask| self.types.codec().generate_flag_mask(*mask));

                quote! { let flags = [#(reader.read_flags(#masks)?),*]; }
            };

            if block.since == 0 {
                let fields = block.fields.iter().map(|field| {
                    let binding = field.field.name.to_binding_ident();
                    let ty = self.types.map_field(field, self.form);
                    let value = self.generate_value_read(field);

                    quote! { let #binding: #ty = #value; }
                });

                return quote! {
                    #flags
                    #(#fields)*
                };
            }

            let since = block.since.to_literal();

            if let [field] = block.fields.as_slice() {
                let binding = field.field.name.to_binding_ident();
                let ty = self.types.map_field(field, self.form);
                let value = self.generate_value_read(field);
                let absent_value = self.generate_absent_value(field);
                let absent_value = ElseBranch(&absent_value);

                return quote! {
                    let #binding: #ty = if reader.minor() >= #since {
                        #flags
                        #value
                    } #absent_value;
                };
            }

            let fields = block.fields.iter().map(|field| {
                let binding = field.field.name.to_binding_ident();
                let ty = self.types.map_field(field, self.form);
                let value = self.generate_value_read(field);

                quote! { let #binding: #ty = #value; }
            });
            let bindings: Vec<Ident> = block
                .fields
                .iter()
                .map(|field| field.field.name.to_binding_ident())
                .collect();
            let absent_values = block
                .fields
                .iter()
                .map(|field| self.generate_absent_value(field));

            quote! {
                let (#(#bindings),*) = if reader.minor() >= #since {
                    #flags
                    #(#fields)*
                    (#(#bindings),*)
                } else {
                    (#(#absent_values),*)
                };
            }
        });

        quote! { #(#blocks)* }
    }

    fn generate_absent_value(&self, field: &FieldPlan<'_>) -> TokenStream2 {
        let std_none = self.types.rust().runtime().item(STD_NONE);
        let Some(fill) = &field.field.fill else {
            return match &field.default {
                Some(default) => self.types.map_form_value(default, &field.ty, self.form),
                None => quote!(#std_none),
            };
        };
        let schema = self.types.rust().schema();
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.field.ty)
                .expect("a fill literal has the field's type");

            self.types.map_form_value(&value, &field.ty, self.form)
        };

        match fill {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(source) => {
                let source_field = self
                    .plan
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source = source.to_binding_ident();

                if self.types.is_copy(&source_field.ty, self.form) {
                    quote!(#source)
                } else {
                    quote!(#source.clone())
                }
            }
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_field = self
                    .plan
                    .fields()
                    .find(|candidate| candidate.field.name == *source)
                    .expect("a fill source is a field of the same struct")
                    .field;
                let source_shape = schema.resolve_shape(&source_field.ty);
                let binding = source.to_binding_ident();
                let branches = values.iter().map(|(from, to)| {
                    let from = schema
                        .resolve_value(from, &source_field.ty)
                        .expect("a map key has the source field's type");
                    let pattern = self.types.rust().map_value(&from, &source_shape);

                    (from, pattern, map_literal(to))
                });

                MatchBranchTable::generate_map(&binding, branches)
            }
        }
    }

    pub fn generate_owned_initializers(
        &self,
        form: Form,
        access: impl Fn(&Field) -> TokenStream2,
    ) -> TokenStream2 {
        let fields = self.plan.fields().map(|field| {
            let ident = field.field.name.to_snake_ident();
            let value = access(field.field);
            let owned_expr = if field.field.optional {
                self.types.to_owned_optional_value(&value, &field.ty, form)
            } else {
                self.types.to_owned_value(&value, &field.ty, form)
            };

            RustDeclarationBuilder::generate_field_init(&ident, &owned_expr)
        });

        quote! { #(#fields),* }
    }

    pub fn generate_initializers(&self) -> TokenStream2 {
        let fields = self.plan.fields().map(|field| {
            let binding = field.field.name.to_binding_ident();

            RustDeclarationBuilder::generate_field_init(
                &field.field.name.to_snake_ident(),
                &quote!(#binding),
            )
        });

        quote! { #(#fields),* }
    }

    fn find_flag(field: &FieldPlan<'_>) -> Option<Bit> {
        match field.value {
            FieldValue::Flag(bit) => Some(bit),
            _ => None,
        }
    }

    fn generate_flag_assignments(
        &self,
        field: &FieldPlan<'_>,
        access: &FieldAccess,
    ) -> TokenStream2 {
        let leaf = |value: &FieldAccess| match Self::find_flag(field) {
            Some(bit) => {
                let set = self.generate_flag_assignment(bit);
                let value = value.generate_value();

                quote! { if #value { #set } }
            }
            None => TokenStream2::new(),
        };
        let flag = Self::find_flag(field).is_some();
        let present_value = FieldAccess::Reference(quote!(value));
        let non_null = |value: &FieldAccess| match field.presence.non_null {
            Some(bit) => {
                let set = self.generate_flag_assignment(bit);

                self.generate_if_some(value, flag, &set, &leaf(&present_value))
            }
            None => leaf(value),
        };

        match field.presence.present {
            Some(bit) => {
                let set = self.generate_flag_assignment(bit);
                let uses_value = flag || field.presence.non_null.is_some();

                self.generate_if_some(access, uses_value, &set, &non_null(&present_value))
            }
            None => non_null(access),
        }
    }

    fn generate_if_some(
        &self,
        option: &FieldAccess,
        uses_value: bool,
        set: &TokenStream2,
        inner: &TokenStream2,
    ) -> TokenStream2 {
        let std_some = self.types.rust().runtime().item(STD_SOME);

        if uses_value {
            let option = option.generate_reference();

            quote! { if let #std_some(value) = #option { #set #inner } }
        } else {
            let option = option.generate_receiver();

            quote! { if #option.is_some() { #set } }
        }
    }

    fn generate_value_write(&self, field: &FieldPlan<'_>, access: &FieldAccess) -> TokenStream2 {
        let [typecast_encode, std_some] = self
            .types
            .rust()
            .runtime()
            .items([TYPECAST_ENCODE, STD_SOME]);
        let codec = self.types.codec_items().codec;

        if Self::find_flag(field).is_some() {
            return TokenStream2::new();
        }

        let leaf = |value: &FieldAccess| {
            let value = value.generate_reference();

            self.types.import_minors().generate_write(
                &field.field.ty,
                quote! { #typecast_encode::<#codec>::encode(#value, writer)?; },
            )
        };
        let present_value = FieldAccess::Reference(quote!(value));
        let pattern = match (field.presence.present, field.presence.non_null) {
            (None, None) => return leaf(access),
            (Some(_), Some(_)) => quote!(#std_some(#std_some(value))),
            _ => quote!(#std_some(value)),
        };
        let leaf = leaf(&present_value);
        let access = access.generate_reference();

        quote! { if let #pattern = #access { #leaf } }
    }

    fn generate_value_read(&self, field: &FieldPlan<'_>) -> TokenStream2 {
        let leaf = match Self::find_flag(field) {
            Some(bit) => self.generate_flag_test(bit),
            None => self.types.import_minors().generate_read(
                &field.field.ty,
                self.types.generate_validated_read(
                    field.ty.non_null(),
                    Some(field.position),
                    self.form,
                ),
            ),
        };
        let non_null = match field.presence.non_null {
            Some(bit) => self.generate_when_set(bit, &leaf),
            None => leaf,
        };

        match field.presence.present {
            Some(bit) => self.generate_when_set(bit, &non_null),
            None => non_null,
        }
    }

    fn generate_flag_assignment(&self, bit: Bit) -> TokenStream2 {
        let Bit { unit, mask } = bit;
        let unit = unit.to_literal();
        let mask = self.types.codec().generate_flag_mask(mask);

        quote! { flags[#unit] |= #mask; }
    }

    fn generate_flag_test(&self, bit: Bit) -> TokenStream2 {
        let Bit { unit, mask } = bit;
        let unit = unit.to_literal();
        let mask = self.types.codec().generate_flag_mask(mask);

        quote! { flags[#unit] & #mask != 0 }
    }

    fn generate_when_set(&self, bit: Bit, value: &TokenStream2) -> TokenStream2 {
        let [std_some, std_none] = self.types.rust().runtime().items([STD_SOME, STD_NONE]);
        let flag_test = self.generate_flag_test(bit);

        quote! {
            if #flag_test {
                #std_some(#value)
            } else {
                #std_none
            }
        }
    }
}
