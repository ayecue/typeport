use proc_macro2::TokenStream;
use quote::quote;
use syn::Ident;
use typedef_schema::{Direction, Field, FillSource, Literal, TypeKind, TypeMigration, TypeShape};

use super::RustMigrationBuilder;
use crate::runtime::{STD_COW, STD_ERR, STD_NONE, STD_RESULT, STD_SOME};
use crate::type_mapper::names::RustIdent;

impl RustMigrationBuilder<'_> {
    #[must_use]
    pub fn convert(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        let [std_result, std_cow] = self.runtime.items([STD_RESULT, STD_COW]);

        if !Self::contains_declared_type(from) {
            return value.clone();
        }

        let error = self.generate_error_type();

        match (from, to) {
            (TypeShape::List(from, _), TypeShape::List(to, _)) => {
                let item = self.convert_to_result(direction, from, to, &quote!(item));
                let items = if cow_lists {
                    quote!(#value.into_owned().into_iter())
                } else {
                    quote!(#value.into_iter())
                };
                let list = quote! {
                    #items
                        .map(|item| #item)
                        .collect::<#std_result<_, #error>>()?
                };

                if cow_lists {
                    quote!(#std_cow::Owned(#list))
                } else {
                    list
                }
            }
            (
                TypeShape::Record {
                    key: from_key,
                    value: from,
                    ..
                },
                TypeShape::Record {
                    key: to_key,
                    value: to,
                    ..
                },
            ) => {
                let key = self.convert(direction, from_key, to_key, &quote!(key), false);
                let item = self.convert(direction, from, to, &quote!(item), false);

                quote! {
                    #value
                        .into_iter()
                        .map(|(key, item)| #std_result::<_, #error>::Ok((#key, #item)))
                        .collect::<#std_result<_, #error>>()?
                }
            }
            (TypeShape::Nullable(from), TypeShape::Nullable(to)) => {
                self.convert_optional(direction, from, to, value, cow_lists)
            }
            (from, to) => {
                let method = Self::find_method(direction, from, to);

                quote!(self.#method(#value)?)
            }
        }
    }

    fn convert_to_result(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &TokenStream,
    ) -> TokenStream {
        let std_result = self.runtime.item(STD_RESULT);
        let error = self.generate_error_type();

        if from.declared_name().is_some() {
            let method = Self::find_method(direction, from, to);

            return quote!(self.#method(#value));
        }

        if let (TypeShape::List(from, _), TypeShape::List(to, _)) = (from, to)
            && Self::contains_declared_type(from)
        {
            let item = self.convert_to_result(direction, from, to, &quote!(item));

            return quote! {
                #value
                    .into_iter()
                    .map(|item| #item)
                    .collect::<#std_result<_, #error>>()
            };
        }

        let value = self.convert(direction, from, to, value, false);

        quote!(#std_result::<_, #error>::Ok(#value))
    }

    fn find_method(direction: Direction, from: &TypeShape<'_>, to: &TypeShape<'_>) -> Ident {
        let ((Direction::Up, _, Some(newer)) | (Direction::Down, Some(newer), _)) =
            (direction, from.declared_name(), to.declared_name())
        else {
            unreachable!("a convertible declared type converts to a declared type");
        };

        Self::to_method_ident(direction, newer)
    }

    /// `to_path` qualifies target fields in fill rules. Fills precede pairs because fills read source fields that pairs move.
    #[must_use]
    pub fn convert_fields(
        &self,
        direction: Direction,
        from: &[&Field],
        (to_path, to): (&str, &[&Field]),
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        let std_none = self.runtime.item(STD_NONE);
        let migration = self.migration();
        let target = migration.resolve_target(direction);
        let alignment = TypeMigration::pair_fields(direction, from, to);
        let pairs = alignment.pairs.iter().map(|(from, to)| {
            let conversion = self.convert_field(direction, from, to, access, cow_lists);
            let ident = to.name.to_snake_ident();

            if ident == conversion.to_string() {
                quote! { #ident, }
            } else {
                quote! { #ident: #conversion, }
            }
        });
        let target_only_fields = alignment.target_only.iter().map(|field| {
            let ident = field.name.to_snake_ident();
            let rules = migration.rules().find_rule_set(direction);
            let value = match rules.find_fill(&format!("{to_path}.{}", field.name)) {
                Some(fill) => self.generate_fill(direction, fill, field, from, access, cow_lists),
                None => match target.resolve_default(field) {
                    Some(default) => self.resolve_target_types(direction).map_field_value(
                        &default,
                        &target.resolve_shape(&field.ty),
                        cow_lists,
                    ),
                    None => quote!(#std_none),
                },
            };

            quote! { #ident: #value, }
        });

        quote! { #(#target_only_fields)* #(#pairs)* }
    }

    /// Includes paired fields and source fields read by copy or map fills.
    #[must_use]
    pub fn collect_read_fields<'f>(
        &self,
        direction: Direction,
        from: &[&'f Field],
        (to_path, to): (&str, &[&'f Field]),
    ) -> Vec<&'f Field> {
        let rules = self.migration().rules().find_rule_set(direction);
        let alignment = TypeMigration::pair_fields(direction, from, to);
        let fill_sources: Vec<&str> = alignment
            .target_only
            .iter()
            .filter_map(
                |field| match rules.find_fill(&format!("{to_path}.{}", field.name))? {
                    FillSource::Constant(_) => None,
                    FillSource::Copy(name) | FillSource::Map { field: name, .. } => {
                        Some(name.as_str())
                    }
                },
            )
            .collect();

        from.iter()
            .copied()
            .filter(|field| {
                fill_sources.contains(&field.name.as_str())
                    || alignment
                        .pairs
                        .iter()
                        .any(|(source, _)| std::ptr::eq(*source, *field))
            })
            .collect()
    }

    fn convert_field(
        &self,
        direction: Direction,
        from: &Field,
        to: &Field,
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        let migration = self.migration();
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let value = access(&from.name.to_snake_ident());
        let (from_shape, to_shape) = (source.resolve_shape(&from.ty), target.resolve_shape(&to.ty));

        if from.optional {
            self.convert_optional(direction, &from_shape, &to_shape, &value, cow_lists)
        } else {
            self.convert(direction, &from_shape, &to_shape, &value, cow_lists)
        }
    }

    fn generate_fill(
        &self,
        direction: Direction,
        fill: &FillSource,
        field: &Field,
        from: &[&Field],
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        let [std_some, std_err] = self.runtime.items([STD_SOME, STD_ERR]);
        let migration = self.migration();
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let target_types = self.resolve_target_types(direction);
        let shape = target.resolve_shape(&field.ty);
        let map_literal = |literal: &Literal| {
            let value = target
                .resolve_value(literal, &field.ty)
                .expect("a fill literal is a value of the field's type");
            let value = target_types.map_field_value(&value, &shape, cow_lists);

            if field.optional {
                quote!(#std_some(#value))
            } else {
                value
            }
        };
        let find_source = |name: &str| {
            from.iter()
                .copied()
                .find(|source_field| source_field.name == name)
                .expect("a fill reads a field of the source struct")
        };

        match fill {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(name) => {
                let source_field = find_source(name);
                let is_copy = self
                    .resolve_source_types(direction)
                    .resolve_derives(&source.resolve_shape(&source_field.ty))
                    .copy;
                let copy = |ident: &Ident| {
                    let value = access(ident);

                    if is_copy {
                        value
                    } else {
                        quote!(#value.clone())
                    }
                };

                self.convert_field(direction, source_field, field, &copy, cow_lists)
            }
            FillSource::Map {
                field: name,
                values,
            } => {
                let source_field = find_source(name);
                let value = access(&source_field.name.to_snake_ident());
                let source_shape = source.resolve_shape(&source_field.ty);
                let source_types = self.resolve_source_types(direction);
                let cases = values.iter().map(|(from_literal, to_literal)| {
                    let pattern = source
                        .resolve_value(from_literal, &source_field.ty)
                        .expect("a mapped value is a value of the source field's type");
                    let pattern = source_types.map_value(&pattern, &source_shape);
                    let to_value = map_literal(to_literal);

                    quote!(#pattern => #to_value,)
                });
                let is_exhaustive = match source_shape {
                    TypeShape::Bool => values.len() == 2,
                    TypeShape::Enumeration(name) => source
                        .find_declaration(name)
                        .and_then(|declaration| match &declaration.kind {
                            TypeKind::Enumeration(members) => Some(members.len()),
                            _ => None,
                        })
                        .is_some_and(|count| count == values.len()),
                    _ => false,
                };
                let error = self.generate_error_type();
                let fallback = (!is_exhaustive).then(|| {
                    let description =
                        format!("`{name}` has a value that maps to no `{}`", field.name);

                    quote!(_ => return #std_err(#error::new(#description)),)
                });

                quote!(match &#value { #(#cases)* #fallback })
            }
        }
    }

    fn convert_optional(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        let std_result = self.runtime.item(STD_RESULT);

        if !Self::contains_declared_type(from) {
            return value.clone();
        }

        let item = if cow_lists && from.declared_name().is_none() {
            let error = self.generate_error_type();
            let item = self.convert(direction, from, to, &quote!(item), true);

            quote!(#std_result::<_, #error>::Ok(#item))
        } else {
            self.convert_to_result(direction, from, to, &quote!(item))
        };

        quote!(#value.map(|item| #item).transpose()?)
    }

    fn contains_declared_type(shape: &TypeShape<'_>) -> bool {
        match shape {
            TypeShape::List(item, _) | TypeShape::Nullable(item) => {
                Self::contains_declared_type(item)
            }
            TypeShape::Record { key, value, .. } => {
                Self::contains_declared_type(key) || Self::contains_declared_type(value)
            }
            TypeShape::Struct(_) | TypeShape::Union(_) | TypeShape::Enumeration(_) => true,
            _ => false,
        }
    }
}
