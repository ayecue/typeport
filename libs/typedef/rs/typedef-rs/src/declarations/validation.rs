use proc_macro2::{Literal, TokenStream};
use quote::{format_ident, quote};
use syn::Ident;
use typedef_schema::{Field, Length, PatternTable, RequirementTable, Schema, TypeShape, Value};

use crate::literal::ToLiteral;
use crate::runtime::{
    RuntimeImportTable, STD_NONE, STD_SOME, TYPEDEF_PATTERN, TYPEDEF_VALIDATABLE,
    TYPEDEF_VALIDATION,
};

pub struct RustValidation<'s> {
    schema: &'s Schema,
    requirements: &'s RequirementTable<'s>,
    runtime: &'s RuntimeImportTable,
}

impl<'s> RustValidation<'s> {
    #[must_use]
    pub fn new(
        schema: &'s Schema,
        requirements: &'s RequirementTable<'s>,
        runtime: &'s RuntimeImportTable,
    ) -> Self {
        Self {
            schema,
            requirements,
            runtime,
        }
    }

    #[must_use]
    pub fn requirements(&self) -> &'s RequirementTable<'s> {
        self.requirements
    }

    #[must_use]
    pub fn generate_pattern_tables(&self) -> TokenStream {
        let typedef_pattern = self.runtime.item(TYPEDEF_PATTERN);
        let patterns = self
            .requirements
            .patterns()
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let table =
                    PatternTable::compile(source).expect("the constraints compile every pattern");
                let ident = Self::format_pattern_ident(index);
                let PatternTable {
                    classes,
                    start,
                    base,
                    next,
                    owner,
                    acceptance,
                } = table;
                let classes = classes.map(u8::to_literal);
                let start = start.to_literal();
                let base = base.into_iter().map(u32::to_literal);
                let next = next.into_iter().map(u16::to_literal);
                let owner = owner.into_iter().map(u16::to_literal);

                quote! {
                    #[doc(hidden)]
                    static #ident: #typedef_pattern = #typedef_pattern {
                        classes: [#(#classes),*],
                        start: #start,
                        base: &[#(#base),*],
                        next: &[#(#next),*],
                        owner: &[#(#owner),*],
                        acceptance: &[#(#acceptance),*],
                    };
                }
            });

        quote! { #(#patterns)* }
    }

    #[must_use]
    pub fn requires(&self, shape: &TypeShape<'_>) -> bool {
        self.requirements.requires(shape)
    }

    #[must_use]
    pub fn generate_validation(&self, shape: &TypeShape<'_>) -> TokenStream {
        let [std_some, std_none, typedef_validation] =
            self.runtime.items([STD_SOME, STD_NONE, TYPEDEF_VALIDATION]);

        match shape {
            TypeShape::String(_, requirements) => {
                let pattern = match &requirements.pattern {
                    Some(pattern) => {
                        let index = self
                            .requirements
                            .find_pattern_index(pattern)
                            .expect("the requirements list every pattern");
                        let ident = Self::format_pattern_ident(index);

                        quote!(#std_some(&#ident))
                    }
                    None => quote!(#std_none),
                };

                self.generate_length_validation(requirements.length, &pattern)
            }
            TypeShape::Bytes(length) => {
                self.generate_length_validation(*length, &quote!(#std_none))
            }
            TypeShape::Number(kind, bounds) if !bounds.is_any() => {
                let (min, max) =
                    Schema::resolve_bounds(*kind, bounds).expect("the constraints verify bounds");

                if kind.is_float() {
                    let bound = |value: Option<Value>, fallback: TokenStream| match value {
                        Some(Value::Float(value)) => {
                            let value = value.to_literal();

                            quote!(#value)
                        }
                        _ => fallback,
                    };
                    let (min, max) = (
                        bound(min, quote!(f64::NEG_INFINITY)),
                        bound(max, quote!(f64::INFINITY)),
                    );

                    return quote!(#typedef_validation::Float { min: #min, max: #max });
                }

                let bound = |value: Option<Value>, fallback: TokenStream| match value {
                    Some(Value::Integer(value)) => {
                        let value = value.to_literal();

                        quote!(#value)
                    }
                    _ => fallback,
                };
                let (min, max) = (bound(min, quote!(i128::MIN)), bound(max, quote!(i128::MAX)));

                quote!(#typedef_validation::Integer { min: #min, max: #max })
            }
            TypeShape::List(item, length) => {
                self.generate_items_validation(*length, &self.generate_validation(item))
            }
            TypeShape::Record { key, value, length } => {
                let (min, max) = Self::extract_bounds(*length);
                let (key, value) = (
                    self.generate_validation(key),
                    self.generate_validation(value),
                );

                quote!(#typedef_validation::Entries { min: #min, max: #max, key: &#key, value: &#value })
            }
            TypeShape::Nullable(inner) => self.generate_validation(inner),
            _ => quote!(#typedef_validation::Any),
        }
    }

    #[must_use]
    pub fn generate_items_validation(&self, length: Length, item: &TokenStream) -> TokenStream {
        let typedef_validation = self.runtime.item(TYPEDEF_VALIDATION);
        let (min, max) = Self::extract_bounds(length);

        quote!(#typedef_validation::Items { min: #min, max: #max, item: &#item })
    }

    #[must_use]
    pub fn generate_value_validation(
        &self,
        value: &TokenStream,
        shape: &TypeShape<'_>,
        position: Option<usize>,
    ) -> Option<TokenStream> {
        let [typedef_validation, typedef_validatable] = self
            .runtime
            .items([TYPEDEF_VALIDATION, TYPEDEF_VALIDATABLE]);

        if !self.requires(shape) {
            return None;
        }

        let validation = self.generate_validation(shape);
        let prepend_position = position.map(|position| {
            let position = position.to_literal();

            quote!(.map_err(|error| error.prepend_position(#position)))
        });

        Some(quote! {{
            const VALIDATION: #typedef_validation = #validation;
            #typedef_validatable::validate(#value, &VALIDATION)#prepend_position?;
        }})
    }

    #[must_use]
    pub fn generate_field_validations(
        &self,
        fields: &[&'s Field],
        access: impl Fn(&Field) -> TokenStream,
    ) -> TokenStream {
        let validations = fields.iter().enumerate().filter_map(|(position, field)| {
            self.generate_value_validation(
                &access(field),
                &self.schema.resolve_shape(&field.ty),
                Some(position),
            )
        });

        quote! { #(#validations)* }
    }

    fn generate_length_validation(&self, length: Length, pattern: &TokenStream) -> TokenStream {
        let typedef_validation = self.runtime.item(TYPEDEF_VALIDATION);
        let (min, max) = Self::extract_bounds(length);

        quote!(#typedef_validation::Length { min: #min, max: #max, pattern: #pattern })
    }

    fn extract_bounds(length: Length) -> (Literal, Literal) {
        (
            length.min.to_literal(),
            length.max.unwrap_or(u32::MAX).to_literal(),
        )
    }

    fn format_pattern_ident(index: usize) -> Ident {
        format_ident!("__TYPEDEF_PATTERN_{}", index)
    }
}
