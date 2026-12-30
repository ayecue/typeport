use proc_macro2::{TokenStream, TokenTree};
use quote::quote;
use syn::Ident;
use typedef_schema::{
    Direction, EffectiveField, Field, FillSource, Literal, NumberKind, NumericConversion,
    PresenceConversion, PresenceKind, TypeKind, TypeMigration, TypeRef, TypeShape,
};

use super::RustMigrationBuilder;
use super::cow_placement::CowPlacement;
use crate::runtime::{
    STD_COW, STD_ERR, STD_NONE, STD_RESULT, STD_SOME, TYPEDEF_FIXED32, TYPEDEF_FIXED64,
};
use crate::type_mapper::names::RustIdent;

impl<'s> RustMigrationBuilder<'s> {
    #[must_use]
    pub fn convert(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        self.convert_value(
            direction,
            from,
            to,
            value,
            CowPlacement::create_uniform(cow_lists),
        )
    }

    fn convert_value(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &TokenStream,
        cow_placement: CowPlacement,
    ) -> TokenStream {
        let [std_result, std_cow, std_some, std_none, std_err] = self
            .runtime
            .items([STD_RESULT, STD_COW, STD_SOME, STD_NONE, STD_ERR]);

        if !Self::needs_conversion(from, to) {
            return self.convert_ownership(to, value, cow_placement);
        }

        match (from, to) {
            (TypeShape::Number(from_kind, _), TypeShape::Number(to_kind, _)) => {
                self.convert_number(*from_kind, *to_kind, value)
            }
            (TypeShape::List(from, _), TypeShape::List(to, _)) => {
                let error = self.generate_error_type();
                let item = self.convert_to_result(direction, from, to, &quote!(item));
                let items = if cow_placement.from {
                    quote!(#value.into_owned().into_iter())
                } else {
                    quote!(#value.into_iter())
                };
                let list = quote! {
                    #items
                        .map(|item| #item)
                        .collect::<#std_result<_, #error>>()?
                };

                if cow_placement.to {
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
                let error = self.generate_error_type();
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
                self.convert_optional(direction, from, to, value, cow_placement)
            }
            (TypeShape::Nullable(from), to) => {
                let error = self.generate_error_type();
                let inner = self.convert_value(direction, from, to, &quote!(item), cow_placement);

                quote! {
                    match #value {
                        #std_some(item) => #inner,
                        #std_none => return #std_err(#error::new("missing required value")),
                    }
                }
            }
            (from, TypeShape::Nullable(to)) => {
                let inner = self.convert_value(direction, from, to, value, cow_placement);

                quote!(#std_some(#inner))
            }
            (from, to) => {
                let method = Self::find_method(direction, from, to);

                quote!(self.#method(#value)?)
            }
        }
    }

    fn convert_ownership(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
        cow_placement: CowPlacement,
    ) -> TokenStream {
        match shape {
            TypeShape::String(..) | TypeShape::List(..)
                if cow_placement.from != cow_placement.to =>
            {
                if cow_placement.to {
                    let std_cow = self.runtime.item(STD_COW);

                    quote!(#std_cow::Owned(#value))
                } else {
                    quote!(#value.into_owned())
                }
            }
            TypeShape::Nullable(inner) => {
                self.convert_optional_ownership(inner, value, cow_placement)
            }
            _ => value.clone(),
        }
    }

    fn convert_optional_ownership(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
        cow_placement: CowPlacement,
    ) -> TokenStream {
        if cow_placement.from == cow_placement.to
            || !matches!(shape, TypeShape::String(..) | TypeShape::List(..))
        {
            return value.clone();
        }

        let std_cow = self.runtime.item(STD_COW);

        if cow_placement.to {
            quote!(#value.map(#std_cow::Owned))
        } else {
            quote!(#value.map(#std_cow::into_owned))
        }
    }

    fn convert_number(&self, from: NumberKind, to: NumberKind, value: &TokenStream) -> TokenStream {
        let raw_value = match from {
            NumberKind::Fixed32 | NumberKind::Fixed64 => quote!(#value.0),
            _ => value.clone(),
        };
        let from_prim = Self::underlying_primitive(from);
        let to_prim = Self::underlying_primitive(to);
        let converted = if from_prim == to_prim {
            raw_value
        } else {
            let target_prim = Self::primitive_tokens(to_prim);

            match NumericConversion::classify(from, to) {
                Some(NumericConversion::Identity) => raw_value,
                Some(NumericConversion::Widen) => quote!(#target_prim::from(#raw_value)),
                Some(NumericConversion::CheckedNarrow) => {
                    let error = self.generate_error_type();

                    quote!(#target_prim::try_from(#raw_value).map_err(|_| #error::new("numeric value out of range"))?)
                }
                None => unreachable!("only convertible numeric kinds reach codegen"),
            }
        };

        match to {
            NumberKind::Fixed32 => {
                let fixed = self.runtime.item(TYPEDEF_FIXED32);

                quote!(#fixed(#converted))
            }
            NumberKind::Fixed64 => {
                let fixed = self.runtime.item(TYPEDEF_FIXED64);

                quote!(#fixed(#converted))
            }
            _ => converted,
        }
    }

    fn underlying_primitive(kind: NumberKind) -> NumberKind {
        match kind {
            NumberKind::Fixed32 => NumberKind::U32,
            NumberKind::Fixed64 => NumberKind::U64,
            other => other,
        }
    }

    fn primitive_tokens(kind: NumberKind) -> TokenStream {
        match kind {
            NumberKind::U8 => quote!(u8),
            NumberKind::U16 => quote!(u16),
            NumberKind::U32 | NumberKind::Fixed32 => quote!(u32),
            NumberKind::U64 | NumberKind::Fixed64 => quote!(u64),
            NumberKind::I8 => quote!(i8),
            NumberKind::I16 => quote!(i16),
            NumberKind::I32 => quote!(i32),
            NumberKind::I64 => quote!(i64),
            NumberKind::F32 => quote!(f32),
            NumberKind::F64 => quote!(f64),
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

        if from.declared_name().is_some() && to.declared_name().is_some() {
            let method = Self::find_method(direction, from, to);

            return quote!(self.#method(#value));
        }

        let error = self.generate_error_type();

        if let (TypeShape::List(from, _), TypeShape::List(to, _)) = (from, to)
            && Self::needs_conversion(from, to)
        {
            let item = self.convert_to_result(direction, from, to, &quote!(item));

            return quote! {
                #value
                    .into_iter()
                    .map(|item| #item)
                    .collect::<#std_result<_, #error>>()
            };
        }

        self.wrap_in_result(self.convert(direction, from, to, value, false))
    }

    fn generate_field_initializer(ident: &Ident, value: &TokenStream) -> TokenStream {
        if *ident == value.to_string() {
            quote! { #ident, }
        } else {
            quote! { #ident: #value, }
        }
    }

    /// Removes a trailing `?` instead of adding `Ok`, as Clippy's `needless_question_mark` requires.
    fn wrap_in_result(&self, value: TokenStream) -> TokenStream {
        let mut tokens: Vec<_> = value.into_iter().collect();

        if matches!(tokens.last(), Some(TokenTree::Punct(mark)) if mark.as_char() == '?') {
            tokens.pop();

            return tokens.into_iter().collect();
        }

        let std_result = self.runtime.item(STD_RESULT);
        let error = self.generate_error_type();
        let value: TokenStream = tokens.into_iter().collect();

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

    /// Returns target fields that have a field-level `Rule::Manual` rule.
    #[must_use]
    pub fn collect_manual_fields(
        &self,
        direction: Direction,
        to_path: &str,
        to: &[&'s Field],
    ) -> Vec<&'s Field> {
        let rules = self.migration().rules().find_rule_set(direction);

        to.iter()
            .copied()
            .filter(|field| rules.is_field_manual(&format!("{to_path}.{}", field.name)))
            .collect()
    }

    /// `to_path` qualifies target fields in fill/manual rules. Fills precede pairs because fills read source fields that pairs move.
    #[must_use]
    pub fn convert_fields(
        &self,
        direction: Direction,
        from: &[&'s Field],
        (to_path, to): (&str, &[&'s Field]),
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_lists: bool,
    ) -> TokenStream {
        let migration = self.migration();
        let alignment = migration.align_schema_fields(direction, from, to);

        if alignment.expanded_flatten {
            return self.convert_flattened_fields(
                direction,
                from,
                (
                    to_path,
                    to,
                    &self.collect_manual_fields(direction, to_path, to),
                ),
                &alignment,
                access,
                CowPlacement::create_uniform(cow_lists),
            );
        }

        let std_none = self.runtime.item(STD_NONE);
        let cow_placement = CowPlacement::create_uniform(cow_lists);
        let target = migration.resolve_target(direction);
        let rules = migration.rules().find_rule_set(direction);
        let direct = TypeMigration::pair_fields(direction, from, to);

        let pairs = direct.pairs.iter().map(|(from_field, to_field)| {
            let ident = to_field.name.to_snake_ident();

            if rules.is_field_manual(&format!("{to_path}.{}", to_field.name)) {
                return quote! { #ident, };
            }

            let conversion =
                self.convert_field(direction, from_field, to_field, access, cow_placement);

            Self::generate_field_initializer(&ident, &conversion)
        });
        let target_only_fields = direct.target_only.iter().map(|field| {
            let ident = field.name.to_snake_ident();

            if rules.is_field_manual(&format!("{to_path}.{}", field.name)) {
                return quote! { #ident, };
            }

            let value = match rules.find_fill(&format!("{to_path}.{}", field.name)) {
                Some(fill) => {
                    self.generate_fill(direction, fill, field, from, access, cow_placement)
                }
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

    fn convert_flattened_fields(
        &self,
        direction: Direction,
        from: &[&'s Field],
        (to_path, to, manual_fields): (&str, &[&'s Field], &[&'s Field]),
        alignment: &typedef_schema::EffectiveFieldAlignment<'s>,
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_placement: CowPlacement,
    ) -> TokenStream {
        let migration = self.migration();
        let target = migration.resolve_target(direction);
        let target_types = self.resolve_target_types(direction);
        let rules = migration.rules().find_rule_set(direction);
        let std_none = self.runtime.item(STD_NONE);
        let mut from_expanded: Vec<EffectiveField<'s>> = Vec::new();

        TypeMigration::expand_local_flatten(
            migration.resolve_source(direction),
            from,
            &mut Vec::new(),
            &mut from_expanded,
        );

        let expanded_from_fields: Vec<&'s Field> =
            from_expanded.iter().map(|ef| ef.field).collect();
        let access_effective = |ef: &EffectiveField<'s>| -> TokenStream {
            if ef.flatten_path.is_empty() {
                access(&ef.field.name.to_snake_ident())
            } else {
                let root = access(&ef.flatten_path[0].name.to_snake_ident());
                let rest = ef.flatten_path[1..].iter().map(|f| f.name.to_snake_ident());
                let leaf = ef.field.name.to_snake_ident();

                quote!(#root #(.#rest)* .#leaf)
            }
        };
        let resolve_cow_placement = |ef: &EffectiveField<'s>| CowPlacement {
            from: cow_placement.from && ef.flatten_path.is_empty(),
            ..cow_placement
        };
        let access_by_name = |ident: &Ident| -> TokenStream {
            let name = ident.to_string();

            if let Some(ef) = from_expanded
                .iter()
                .find(|ef| ef.field.name.to_snake_ident() == name)
            {
                access_effective(ef)
            } else {
                access(ident)
            }
        };

        let mut fills = TokenStream::new();
        let mut tokens = TokenStream::new();

        for &top_field in to {
            let ident = top_field.name.to_snake_ident();

            if manual_fields
                .iter()
                .any(|field| std::ptr::eq(*field, top_field))
            {
                tokens.extend(quote! { #ident, });
                continue;
            }

            if top_field.flatten
                && let TypeRef::Declaration(struct_name) = top_field.ty.non_null()
                && let Some(decl) = target.find_declaration(struct_name)
                && decl.origin.is_none()
                && matches!(decl.kind, TypeKind::Struct { .. })
            {
                let inner_fields = target.resolve_struct_fields(decl);
                let inner_type = target_types.map_declared_type(struct_name);
                let inner_tokens = self.convert_flattened_fields(
                    direction,
                    from,
                    (to_path, &inner_fields, manual_fields),
                    alignment,
                    access,
                    CowPlacement {
                        to: false,
                        ..cow_placement
                    },
                );

                tokens.extend(quote! { #ident: #inner_type { #inner_tokens }, });
                continue;
            }

            if let Some((ef, _)) = alignment
                .pairs
                .iter()
                .find(|(_, et)| std::ptr::eq(et.field, top_field))
            {
                let expr = self.convert_field(
                    direction,
                    ef.field,
                    top_field,
                    &|_| access_effective(ef),
                    resolve_cow_placement(ef),
                );

                tokens.extend(Self::generate_field_initializer(&ident, &expr));
            } else if let Some(fill) = rules.find_fill(&format!("{to_path}.{}", top_field.name)) {
                let fill_cow_placement = Self::find_fill_source(fill)
                    .and_then(|name| from_expanded.iter().find(|ef| ef.field.name == name))
                    .map_or(cow_placement, resolve_cow_placement);
                let value = self.generate_fill(
                    direction,
                    fill,
                    top_field,
                    &expanded_from_fields,
                    &access_by_name,
                    fill_cow_placement,
                );

                fills.extend(Self::generate_field_initializer(&ident, &value));
            } else {
                let value = match target.resolve_default(top_field) {
                    Some(default) => target_types.map_field_value(
                        &default,
                        &target.resolve_shape(&top_field.ty),
                        cow_placement.to,
                    ),
                    None => quote!(#std_none),
                };

                tokens.extend(quote! { #ident: #value, });
            }
        }

        quote! { #fills #tokens }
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
        let has_unpaired_flatten = alignment.source_only.iter().any(|f| f.flatten)
            || alignment.target_only.iter().any(|f| f.flatten)
            || alignment.pairs.iter().any(|(f, t)| f.flatten != t.flatten);

        if has_unpaired_flatten {
            return from.to_vec();
        }

        let fill_sources: Vec<&str> = alignment
            .target_only
            .iter()
            .filter_map(|field| {
                Self::find_fill_source(rules.find_fill(&format!("{to_path}.{}", field.name))?)
            })
            .collect();

        from.iter()
            .copied()
            .filter(|field| {
                fill_sources.contains(&field.name.as_str())
                    || alignment.pairs.iter().any(|(source, target)| {
                        std::ptr::eq(*source, *field)
                            && !rules.is_field_manual(&format!("{to_path}.{}", target.name))
                    })
            })
            .collect()
    }

    fn find_fill_source(fill: &FillSource) -> Option<&str> {
        match fill {
            FillSource::Constant(_) => None,
            FillSource::Copy(name) | FillSource::Map { field: name, .. } => Some(name),
        }
    }

    pub(crate) fn convert_field(
        &self,
        direction: Direction,
        from: &Field,
        to: &Field,
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_placement: CowPlacement,
    ) -> TokenStream {
        let [std_some, std_none, std_err] = self.runtime.items([STD_SOME, STD_NONE, STD_ERR]);
        let migration = self.migration();
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let value = access(&from.name.to_snake_ident());
        let from_inner = source.resolve_shape(from.ty.non_null());
        let to_inner = target.resolve_shape(to.ty.non_null());
        let from_presence = PresenceKind::of(from);
        let to_presence = PresenceKind::of(to);

        match PresenceConversion::classify(from_presence, to_presence) {
            PresenceConversion::Same => match from_presence {
                PresenceKind::Required => {
                    self.convert_value(direction, &from_inner, &to_inner, &value, cow_placement)
                }
                PresenceKind::Optional | PresenceKind::Nullable => {
                    self.convert_optional(direction, &from_inner, &to_inner, &value, cow_placement)
                }
                PresenceKind::OptionalNullable => {
                    if Self::needs_conversion(&from_inner, &to_inner) {
                        let inner = self.wrap_in_result(self.convert_optional(
                            direction,
                            &from_inner,
                            &to_inner,
                            &quote!(inner),
                            cow_placement,
                        ));

                        quote!(#value.map(|inner| #inner).transpose()?)
                    } else {
                        let inner = self.convert_optional_ownership(
                            &to_inner,
                            &quote!(inner),
                            cow_placement,
                        );

                        if inner.to_string() == "inner" {
                            value
                        } else {
                            quote!(#value.map(|inner| #inner))
                        }
                    }
                }
            },
            PresenceConversion::SwapOptionalNullable => {
                self.convert_optional(direction, &from_inner, &to_inner, &value, cow_placement)
            }
            PresenceConversion::Widen => match (from_presence, to_presence) {
                (PresenceKind::Required, PresenceKind::Optional | PresenceKind::Nullable) => {
                    let inner = self.convert_value(
                        direction,
                        &from_inner,
                        &to_inner,
                        &value,
                        cow_placement,
                    );

                    quote!(#std_some(#inner))
                }
                (PresenceKind::Required, PresenceKind::OptionalNullable) => {
                    let inner = self.convert_value(
                        direction,
                        &from_inner,
                        &to_inner,
                        &value,
                        cow_placement,
                    );

                    quote!(#std_some(#std_some(#inner)))
                }
                (PresenceKind::Optional, PresenceKind::OptionalNullable) => {
                    let converted = self.convert_optional(
                        direction,
                        &from_inner,
                        &to_inner,
                        &value,
                        cow_placement,
                    );

                    quote!(#converted.map(#std_some))
                }
                (PresenceKind::Nullable, PresenceKind::OptionalNullable) => {
                    let converted = self.convert_optional(
                        direction,
                        &from_inner,
                        &to_inner,
                        &value,
                        cow_placement,
                    );

                    quote!(#std_some(#converted))
                }
                _ => unreachable!("widen only covers these presence transitions"),
            },
            PresenceConversion::FlattenOptionalNullable => {
                let flattened = quote!(#value.flatten());

                self.convert_optional(direction, &from_inner, &to_inner, &flattened, cow_placement)
            }
            PresenceConversion::NarrowToRequired => {
                let source_opt = if from_presence == PresenceKind::OptionalNullable {
                    quote!(#value.flatten())
                } else {
                    value
                };
                let converted = self.convert_value(
                    direction,
                    &from_inner,
                    &to_inner,
                    &quote!(item),
                    cow_placement,
                );
                let fallback = match target.resolve_default(to) {
                    Some(default) => self.resolve_target_types(direction).map_field_value(
                        &default,
                        &to_inner,
                        cow_placement.to,
                    ),
                    None => {
                        let error = self.generate_error_type();
                        let description = format!("missing required field `{}`", to.name);

                        quote!(return #std_err(#error::new(#description)))
                    }
                };

                quote! {
                    match #source_opt {
                        #std_some(item) => #converted,
                        #std_none => #fallback,
                    }
                }
            }
        }
    }

    fn generate_fill(
        &self,
        direction: Direction,
        fill: &FillSource,
        field: &Field,
        from: &[&Field],
        access: &dyn Fn(&Ident) -> TokenStream,
        cow_placement: CowPlacement,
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
            let value = target_types.map_field_value(&value, &shape, cow_placement.to);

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

                self.convert_field(direction, source_field, field, &copy, cow_placement)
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

    pub(crate) fn convert_optional(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &TokenStream,
        cow_placement: CowPlacement,
    ) -> TokenStream {
        if !Self::needs_conversion(from, to) {
            return self.convert_optional_ownership(to, value, cow_placement);
        }

        let item = if cow_placement != CowPlacement::NONE && from.declared_name().is_none() {
            self.wrap_in_result(self.convert_value(
                direction,
                from,
                to,
                &quote!(item),
                cow_placement,
            ))
        } else {
            self.convert_to_result(direction, from, to, &quote!(item))
        };

        quote!(#value.map(|item| #item).transpose()?)
    }

    #[must_use]
    pub fn needs_conversion(from: &TypeShape<'_>, to: &TypeShape<'_>) -> bool {
        match (from, to) {
            (TypeShape::Number(a, _), TypeShape::Number(b, _)) => a != b,
            (TypeShape::List(a, _), TypeShape::List(b, _))
            | (TypeShape::Nullable(a), TypeShape::Nullable(b)) => Self::needs_conversion(a, b),
            (TypeShape::Nullable(_), _)
            | (_, TypeShape::Nullable(_))
            | (TypeShape::Struct(_), TypeShape::Struct(_))
            | (TypeShape::Union(_), TypeShape::Union(_))
            | (TypeShape::Enumeration(_), TypeShape::Enumeration(_)) => true,
            (
                TypeShape::Record {
                    key: ak, value: av, ..
                },
                TypeShape::Record {
                    key: bk, value: bv, ..
                },
            ) => Self::needs_conversion(ak, bk) || Self::needs_conversion(av, bv),
            _ => false,
        }
    }
}
