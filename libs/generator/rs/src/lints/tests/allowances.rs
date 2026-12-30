use support::{allow, parse_float};

#[path = "support/allowances.rs"]
mod support;

use super::AllowanceSet;

#[test]
fn should_preserve_function_bodies_and_allow_only_those_over_the_line_limit() {
    // The opening and closing lines count toward the limit.
    let statements = (0..AllowanceSet::MAX_LINES - 2).map(|i| quote::quote!(write(#i);));
    let body = quote::quote!(#(#statements)*);
    let allowed = allow(syn::parse_quote! {
        fn short() { #body }
        impl Writer { pub fn long(&self) { #body finish(); } }
        trait Write { fn defaulted(&self) { #body finish(); } }
    });
    let allowance = quote::quote! {
        #[allow(clippy::too_many_lines, reason = "one part per item of the schema")]
    };

    assert_eq!(
        allowed,
        quote::quote! {
            fn short() { #body }
            impl Writer { #allowance pub fn long(&self) { #body finish(); } }
            trait Write { #allowance fn defaulted(&self) { #body finish(); } }
        }
        .to_string()
    );
}

#[test]
fn should_take_numbers_close_to_a_constant_as_clippy_does() {
    for text in [
        "1.5708",
        "-1.5708",
        "3.14",
        "3.142",
        "3.14159f32",
        "2.7183",
        "6.2832",
        "1.618034",
        "1.570_8",
    ] {
        assert!(
            AllowanceSet::is_approximate_constant(&parse_float(text)),
            "{text}"
        );
    }

    for text in ["1.5", "1.571", "1.5707964", "0.5", "2.71", "1.5709"] {
        assert!(
            !AllowanceSet::is_approximate_constant(&parse_float(text)),
            "{text}"
        );
    }
}

#[test]
fn should_allow_an_approximate_constant_on_the_item_that_states_it() {
    let allowed = allow(syn::parse_quote! {
        impl Input {
            const PITCH: Validation = Validation::Float { min: -1.5708, max: 1.5708 };
            const WALK: Validation = Validation::Float { min: -1.0, max: 1.0 };
        }
    });

    assert_eq!(
        allowed,
        quote::quote! {
            impl Input {
                #[allow(
                    clippy::approx_constant,
                    reason = "the schema states this number, not the constant it is close to"
                )]
                const PITCH: Validation = Validation::Float { min: -1.5708, max: 1.5708 };
                const WALK: Validation = Validation::Float { min: -1.0, max: 1.0 };
            }
        }
        .to_string()
    );
}

#[test]
fn should_allow_similar_field_bindings_only_in_the_function_that_binds_them() {
    let allowed = allow(syn::parse_quote! {
        fn decode() {
            let (field_i32, field_u32) = read();
        }
        fn encode(field_value: u32) {
            write(field_value);
        }
    });

    assert_eq!(
        allowed,
        quote::quote! {
            #[allow(clippy::similar_names, reason = "bindings preserve the schema's field names")]
            fn decode() {
                let (field_i32, field_u32) = read();
            }
            fn encode(field_value: u32) {
                write(field_value);
            }
        }
        .to_string()
    );
}

#[test]
fn should_allow_string_and_vec_references_in_trait_methods() {
    let allowed = allow(syn::parse_quote! {
        trait Migration {
            fn up_shelf(&self, shelf: &String, id: &u32) -> u32;
            fn up_labels(&self, labels: &Vec<u32>) -> u32;
            fn up_place(&self, value: &Place, name: &str) -> u32;
        }
    });
    let allowance = quote::quote! {
        #[allow(clippy::ptr_arg, reason = "the schema declares the type of this field")]
    };

    assert_eq!(
        allowed,
        quote::quote! {
            trait Migration {
                #allowance fn up_shelf(&self, shelf: &String, id: &u32) -> u32;
                #allowance fn up_labels(&self, labels: &Vec<u32>) -> u32;
                fn up_place(&self, value: &Place, name: &str) -> u32;
            }
        }
        .to_string()
    );
}

#[test]
fn should_allow_what_the_schema_declares_on_a_struct() {
    let allowed = allow(syn::parse_quote! {
        pub struct Flags {
            pub a: bool,
            pub b: bool,
            pub c: bool,
            pub d: bool,
            pub value: Option<Option<u32>>,
        }
    });

    assert!(
        allowed.contains("clippy :: struct_excessive_bools"),
        "{allowed}"
    );
    assert!(allowed.contains("clippy :: option_option"), "{allowed}");
    assert!(
        !allowed.contains("clippy :: struct_field_names"),
        "{allowed}"
    );
}

#[test]
fn should_allow_fields_named_after_their_struct() {
    let allowed = allow(syn::parse_quote! {
        pub struct Daemon {
            pub name: String,
            pub daemon_port: u16,
            pub enabled: bool,
        }
    });

    assert!(
        allowed.contains("clippy :: struct_field_names"),
        "{allowed}"
    );
}

#[test]
fn should_allow_variants_named_after_their_enum_or_sharing_a_word() {
    for enumeration in [
        quote::quote!(
            pub enum Cake {
                BlackForestCake,
                Hummingbird,
                Battenberg,
            }
        ),
        quote::quote!(
            pub enum Cake {
                CakeBlackForest,
                Hummingbird,
                Battenberg,
            }
        ),
        quote::quote!(
            pub enum Dessert {
                BlackForestCake,
                HummingbirdCake,
                BattenbergCake,
            }
        ),
        quote::quote!(
            pub enum Dessert {
                CakeBlackForest,
                CakeHummingbird,
                CakeBattenberg,
            }
        ),
    ] {
        let allowed = allow(syn::parse2(enumeration).expect("an enum"));

        assert!(
            allowed.contains("clippy :: enum_variant_names"),
            "{allowed}"
        );
    }

    for enumeration in [
        quote::quote!(
            pub enum Side {
                Left,
                Right,
            }
        ),
        quote::quote!(
            pub enum Dessert {
                BlackForestCake,
                HummingbirdCake,
            }
        ),
        quote::quote!(
            pub enum Unit {
                Centimeter,
                Inch,
                Unit,
            }
        ),
    ] {
        let allowed = allow(syn::parse2(enumeration).expect("an enum"));

        assert!(!allowed.contains("enum_variant_names"), "{allowed}");
    }
}
