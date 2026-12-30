use std::f64::consts;

use syn::visit_mut::{self, VisitMut};
use syn::{
    Attribute, Field, Fields, GenericArgument, ImplItemConst, ImplItemFn, ItemConst, ItemEnum,
    ItemFn, ItemStatic, ItemStruct, LitFloat, PathArguments, TraitItemConst, TraitItemFn, Type,
};

/// Allows the pedantic Clippy lints that a schema's own numbers and names can raise, on the generated item that
/// raises them: a number close to a constant such as `1.5708`, variants named after their enum or sharing a word, a
/// struct of many `bool` fields, fields named after their struct, similar field bindings,
/// a nullable optional field, a `&String` or `&Vec` parameter, and a function over the line limit.
#[derive(Default)]
pub(crate) struct AllowanceSet {
    has_approximate_constant: bool,
    field_binding_count: usize,
}

impl AllowanceSet {
    /// Clippy's `approx_constant` list: each constant, and the digits a literal needs past them to count as it.
    /// `EULER_GAMMA` and `GOLDEN_RATIO` aren't stable in `std` yet.
    const KNOWN_CONSTANTS: [(f64, usize); 21] = [
        (consts::E, 4),
        (consts::FRAC_1_PI, 4),
        (consts::FRAC_1_SQRT_2, 5),
        (consts::FRAC_2_PI, 5),
        (consts::FRAC_2_SQRT_PI, 5),
        (consts::FRAC_PI_2, 5),
        (consts::FRAC_PI_3, 5),
        (consts::FRAC_PI_4, 5),
        (consts::FRAC_PI_6, 5),
        (consts::FRAC_PI_8, 5),
        (consts::LN_2, 5),
        (consts::LN_10, 5),
        (consts::LOG2_10, 5),
        (consts::LOG2_E, 5),
        (consts::LOG10_2, 5),
        (consts::LOG10_E, 5),
        (consts::PI, 3),
        (consts::SQRT_2, 5),
        (consts::TAU, 3),
        (0.577_215_664_901_532_9, 5),
        (1.618_033_988_749_895, 5),
    ];
    /// Clippy's `struct_excessive_bools` takes up to three.
    const MAX_BOOLS: usize = 3;
    /// Clippy's `too_many_lines` counts up to 100 lines of a body, as written in its file. The line count of a
    /// function formatted alone is close to it but not equal, so the allowance starts early.
    const MAX_LINES: usize = 90;
    /// Clippy's `struct_field_names` looks at structs of at least three fields.
    const MIN_NAMED_FIELDS: usize = 3;
    /// Clippy's `enum_variant_names` looks for a word all variants share in enums of at least three variants.
    const MIN_VARIANT_COUNT: usize = 3;

    fn create_allowance(lint: &str, reason: &str) -> Attribute {
        let lint: syn::Path = syn::parse_str(&format!("clippy::{lint}")).expect("a lint path");

        syn::parse_quote!(#[allow(#lint, reason = #reason)])
    }

    /// Clippy's `is_approx_const`, as releases before and since 1.93 have it: the literal's digits are a constant,
    /// cut short or rounded. An allowance Clippy doesn't need costs nothing, so a literal either takes counts.
    fn is_approximate_constant(literal: &LitFloat) -> bool {
        let Ok(value) = literal.base10_parse::<f64>() else {
            return false;
        };
        let abs = value.abs();

        // Every constant in `KNOWN_CONSTANTS` lies in [0.318, 6.284].
        if !(0.3..=6.3).contains(&abs) {
            return false;
        }

        let text = literal.to_string().replace('_', "");
        let digits = text
            .strip_suffix(literal.suffix())
            .unwrap_or(&text)
            .trim_start_matches('-');
        let value_text = abs.to_string();
        let fraction_digits = digits
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len());

        Self::KNOWN_CONSTANTS.iter().any(|&(constant, min_digits)| {
            if digits.len() <= min_digits || (abs - constant).abs() > 0.01 {
                return false;
            }

            let constant_text = constant.to_string();

            constant_text.starts_with(digits)
                || (value_text.len() > min_digits && constant_text.starts_with(&value_text))
                || format!("{constant:0width$.fraction_digits$}", width = digits.len()) == digits
                || format!("{constant:.*}", digits.len().saturating_sub(2)) == digits
        })
    }

    fn visit_body(&mut self, attrs: &mut Vec<Attribute>, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::take(self);

        visit(self);
        if self.has_approximate_constant {
            attrs.push(Self::create_allowance(
                "approx_constant",
                "the schema states this number, not the constant it is close to",
            ));
        }

        if self.field_binding_count > 1 {
            attrs.push(Self::create_allowance(
                "similar_names",
                "bindings preserve the schema's field names",
            ));
        }

        *self = outer;
    }

    fn may_exceed_line_limit(sig: &syn::Signature, block: &mut syn::Block) -> bool {
        struct LineBound {
            bound: usize,
        }

        impl VisitMut for LineBound {
            fn visit_stmt_mut(&mut self, stmt: &mut syn::Stmt) {
                self.bound += 3;
                if self.bound <= AllowanceSet::MAX_LINES {
                    visit_mut::visit_stmt_mut(self, stmt);
                }
            }

            fn visit_arm_mut(&mut self, arm: &mut syn::Arm) {
                self.bound += 3;
                if self.bound <= AllowanceSet::MAX_LINES {
                    visit_mut::visit_arm_mut(self, arm);
                }
            }

            fn visit_field_value_mut(&mut self, field: &mut syn::FieldValue) {
                self.bound += 2;
                if self.bound <= AllowanceSet::MAX_LINES {
                    visit_mut::visit_field_value_mut(self, field);
                }
            }

            fn visit_expr_mut(&mut self, expr: &mut syn::Expr) {
                self.bound += match expr {
                    syn::Expr::If(_)
                    | syn::Expr::Match(_)
                    | syn::Expr::ForLoop(_)
                    | syn::Expr::While(_)
                    | syn::Expr::Loop(_)
                    | syn::Expr::Block(_)
                    | syn::Expr::Closure(_) => 3,
                    syn::Expr::Call(call) => 1 + call.args.len(),
                    syn::Expr::MethodCall(call) => 1 + call.args.len(),
                    syn::Expr::Array(array) => 1 + array.elems.len(),
                    syn::Expr::Tuple(tuple) => 1 + tuple.elems.len(),
                    syn::Expr::Struct(struct_expr) => 2 + struct_expr.fields.len(),
                    syn::Expr::Macro(_) => 4,
                    _ => 0,
                };
                if self.bound <= AllowanceSet::MAX_LINES {
                    visit_mut::visit_expr_mut(self, expr);
                }
            }
        }

        let mut estimator = LineBound {
            bound: 4 + sig.inputs.len() * 2 + sig.generics.params.len() * 2,
        };

        estimator.visit_block_mut(block);

        estimator.bound > Self::MAX_LINES
    }

    fn allow_long_function(
        attrs: &mut Vec<Attribute>,
        vis: &syn::Visibility,
        sig: &syn::Signature,
        block: &mut syn::Block,
    ) {
        if !Self::may_exceed_line_limit(sig, block) {
            return;
        }

        // prettyplease takes a complete file. Move the statements into it
        // temporarily so counting lines does not clone the function body.
        let mut file = syn::File {
            shebang: None,
            attrs: Vec::new(),
            items: vec![syn::Item::Fn(ItemFn {
                attrs: Vec::new(),
                vis: vis.clone(),
                sig: sig.clone(),
                block: Box::new(syn::Block {
                    brace_token: block.brace_token,
                    stmts: std::mem::take(&mut block.stmts),
                }),
            })],
        };
        let text = prettyplease::unparse(&file);
        let Some(syn::Item::Fn(function)) = file.items.pop() else {
            unreachable!("the file contains one function")
        };

        block.stmts = function.block.stmts;

        if text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .nth(Self::MAX_LINES)
            .is_some()
        {
            attrs.push(Self::create_allowance(
                "too_many_lines",
                "one part per item of the schema",
            ));
        }
    }

    fn is_bool(ty: &Type) -> bool {
        matches!(ty, Type::Path(path) if path.qself.is_none() && path.path.is_ident("bool"))
    }

    fn has_string_or_vec_reference(sig: &syn::Signature) -> bool {
        sig.inputs.iter().any(|input| {
            let syn::FnArg::Typed(parameter) = input else {
                return false;
            };
            let Type::Reference(reference) = &*parameter.ty else {
                return false;
            };

            matches!(
                &*reference.elem,
                Type::Path(path) if path
                    .path
                    .segments
                    .last()
                    .is_some_and(|segment| segment.ident == "String" || segment.ident == "Vec")
            )
        })
    }

    fn extract_option_type(ty: &Type) -> Option<&Type> {
        let Type::Path(path) = ty else {
            return None;
        };
        let segment = path.path.segments.last()?;
        let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return None;
        };

        match arguments.args.first() {
            Some(GenericArgument::Type(inner)) if segment.ident == "Option" => Some(inner),
            _ => None,
        }
    }

    fn convert_to_snake_case(name: &str) -> String {
        let mut snake = String::with_capacity(name.len() + 4);

        for (index, character) in name.chars().enumerate() {
            if character.is_uppercase() && index > 0 {
                snake.push('_');
            }

            snake.extend(character.to_lowercase());
        }

        snake
    }

    fn split_camel_case(name: &str) -> Vec<&str> {
        let mut words = Vec::new();
        let mut start = 0;

        for (index, character) in name.char_indices().skip(1) {
            if character.is_uppercase() {
                words.push(&name[start..index]);
                start = index;
            }
        }

        words.push(&name[start..]);

        words
    }

    /// Clippy's `enum_variant_names`: a variant starts or ends with the enum's name, or all variants share a word at
    /// their start or end.
    fn repeats_variant_names(item: &ItemEnum) -> bool {
        let enum_name = item.ident.to_string();
        let names: Vec<String> = item
            .variants
            .iter()
            .map(|variant| variant.ident.to_string())
            .collect();
        let repeats_enum_name = names.iter().any(|name| {
            name.len() > enum_name.len()
                && (name.starts_with(&enum_name) || name.ends_with(&enum_name))
        });
        let words: Vec<Vec<&str>> = names
            .iter()
            .map(|name| Self::split_camel_case(name))
            .collect();
        let shares_word = words.len() >= Self::MIN_VARIANT_COUNT
            && (words
                .iter()
                .all(|variant| variant.first() == words[0].first())
                || words
                    .iter()
                    .all(|variant| variant.last() == words[0].last()));

        repeats_enum_name || shares_word
    }

    /// Clippy's `struct_field_names`: a field starts or ends with the struct's name, or all fields share a word at
    /// their start or end.
    fn repeats_names(item: &ItemStruct) -> bool {
        let Fields::Named(fields) = &item.fields else {
            return false;
        };

        if fields.named.len() < Self::MIN_NAMED_FIELDS {
            return false;
        }

        let names: Vec<String> = fields
            .named
            .iter()
            .filter_map(|field| field.ident.as_ref())
            .map(|ident| ident.to_string().trim_start_matches("r#").to_owned())
            .collect();
        let struct_name = Self::convert_to_snake_case(&item.ident.to_string());
        let struct_words: Vec<&str> = struct_name.split('_').collect();
        let field_words: Vec<Vec<&str>> =
            names.iter().map(|name| name.split('_').collect()).collect();
        let repeats_struct_name = field_words.iter().any(|words| {
            words.len() >= struct_words.len()
                && (words.starts_with(&struct_words)
                    || words.len() > struct_words.len() && words.ends_with(&struct_words))
        });
        let all_bools = fields.named.iter().all(|field| Self::is_bool(&field.ty));
        let shares_word = field_words.iter().all(|words| words.len() > 1)
            && (field_words
                .iter()
                .all(|words| words[0] == field_words[0][0])
                || field_words
                    .iter()
                    .all(|words| words.last() == field_words[0].last()));

        repeats_struct_name || (shares_word && !all_bools)
    }
}

impl VisitMut for AllowanceSet {
    fn visit_pat_ident_mut(&mut self, pattern: &mut syn::PatIdent) {
        if pattern.ident.to_string().starts_with("field_") {
            self.field_binding_count += 1;
        }

        visit_mut::visit_pat_ident_mut(self, pattern);
    }

    fn visit_lit_float_mut(&mut self, literal: &mut LitFloat) {
        if Self::is_approximate_constant(literal) {
            self.has_approximate_constant = true;
        }
    }

    fn visit_item_fn_mut(&mut self, item: &mut ItemFn) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| visit_mut::visit_item_fn_mut(this, item));
        Self::allow_long_function(&mut attrs, &item.vis, &item.sig, &mut item.block);
        item.attrs = attrs;
    }

    fn visit_impl_item_fn_mut(&mut self, item: &mut ImplItemFn) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| {
            visit_mut::visit_impl_item_fn_mut(this, item);
        });
        Self::allow_long_function(&mut attrs, &item.vis, &item.sig, &mut item.block);
        item.attrs = attrs;
    }

    fn visit_trait_item_fn_mut(&mut self, item: &mut TraitItemFn) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| {
            visit_mut::visit_trait_item_fn_mut(this, item);
        });
        if Self::has_string_or_vec_reference(&item.sig) {
            attrs.push(Self::create_allowance(
                "ptr_arg",
                "the schema declares the type of this field",
            ));
        }

        if let Some(block) = &mut item.default {
            Self::allow_long_function(&mut attrs, &syn::Visibility::Inherited, &item.sig, block);
        }

        item.attrs = attrs;
    }

    fn visit_item_const_mut(&mut self, item: &mut ItemConst) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| {
            visit_mut::visit_item_const_mut(this, item);
        });
        item.attrs = attrs;
    }

    fn visit_item_static_mut(&mut self, item: &mut ItemStatic) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| {
            visit_mut::visit_item_static_mut(this, item);
        });
        item.attrs = attrs;
    }

    fn visit_impl_item_const_mut(&mut self, item: &mut ImplItemConst) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| {
            visit_mut::visit_impl_item_const_mut(this, item);
        });
        item.attrs = attrs;
    }

    fn visit_trait_item_const_mut(&mut self, item: &mut TraitItemConst) {
        let mut attrs = std::mem::take(&mut item.attrs);

        self.visit_body(&mut attrs, |this| {
            visit_mut::visit_trait_item_const_mut(this, item);
        });
        item.attrs = attrs;
    }

    fn visit_item_enum_mut(&mut self, item: &mut ItemEnum) {
        if Self::repeats_variant_names(item) {
            item.attrs.push(Self::create_allowance(
                "enum_variant_names",
                "the schema names these variants",
            ));
        }

        visit_mut::visit_item_enum_mut(self, item);
    }

    fn visit_item_struct_mut(&mut self, item: &mut ItemStruct) {
        let bools = item
            .fields
            .iter()
            .filter(|field| Self::is_bool(&field.ty))
            .count();

        if bools > Self::MAX_BOOLS {
            item.attrs.push(Self::create_allowance(
                "struct_excessive_bools",
                "the schema declares these fields",
            ));
        }

        if Self::repeats_names(item) {
            item.attrs.push(Self::create_allowance(
                "struct_field_names",
                "the schema names these fields",
            ));
        }

        visit_mut::visit_item_struct_mut(self, item);
    }

    fn visit_field_mut(&mut self, field: &mut Field) {
        if Self::extract_option_type(&field.ty)
            .and_then(Self::extract_option_type)
            .is_some()
        {
            field.attrs.push(Self::create_allowance(
                "option_option",
                "an optional field that may be null",
            ));
        }

        visit_mut::visit_field_mut(self, field);
    }
}

#[cfg(test)]
#[path = "tests/allowances.rs"]
mod tests;
