pub mod rs;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{File, Item};
use typedef_rs::{
    RuntimeImportTable, RustCodec, RustDeclarationBuilder, RustIdent, RustTypeMapper,
    RustValidation,
};
use typedef_schema::{RequirementTable, Schema, TypeDeclaration};

pub const SETTINGS: &str = r#"
enum Level {
    Warning = 1,
    Error = 4,
}

const MAX_CHARS: u32 = 160000;

struct Settings {
    name: string(1..=8) = "tool",
    max_chars: u32(1..=160000) = MAX_CHARS,
    level?: Level,
}

struct Point { x: u8, y: u8 }

struct Measure { value: f64 = 1.5 }

union Output {
    Text(string(match "[a-z]+")),
    File { path: string, append: bool = false },
    Nothing,
}
"#;

pub struct MarkerCodec;

impl RustCodec for MarkerCodec {
    fn generate_type_items(&self, declaration: &TypeDeclaration) -> TokenStream {
        let ident = format_ident!("{}Codec", declaration.name.to_pascal_ident());

        quote!(struct #ident;)
    }
}

pub fn declare(source: &str) -> Vec<Item> {
    let schema = Schema::parse(source).unwrap();
    let runtime = RuntimeImportTable::new();
    let requirements = RequirementTable::new(&schema);
    let types = RustTypeMapper::new(&schema, None, &runtime);
    let validation = RustValidation::new(&schema, &requirements, &runtime);
    let builder = RustDeclarationBuilder::new(&types, &validation).with_codec(&MarkerCodec);

    runtime.declare_names(builder.list_declared_names());

    let tokens = builder.generate_declarations();

    syn::parse2::<File>(tokens).unwrap().items
}

pub fn format_item(items: &[Item], matches: impl Fn(&Item) -> bool) -> String {
    let item = items
        .iter()
        .find(|item| matches(item))
        .expect("the item is declared");

    quote!(#item).to_string()
}

pub fn find_impl_type(item: &Item, name: &str) -> Option<String> {
    let Item::Impl(implementation) = item else {
        return None;
    };
    let (_, path, _) = implementation.trait_.as_ref()?;

    (path.segments.last()?.ident == name).then(|| {
        let ty = &implementation.self_ty;

        quote!(#ty).to_string()
    })
}

pub fn list_item_names(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item {
            Item::Const(constant) => format!("const {}", constant.ident),
            Item::Struct(structure) => format!("struct {}", structure.ident),
            Item::Enum(enumeration) => format!("enum {}", enumeration.ident),
            Item::Static(value) => format!("static {}", value.ident),
            Item::Impl(implementation) => {
                let ty = &implementation.self_ty;
                let ty = quote!(#ty).to_string();

                match &implementation.trait_ {
                    Some((_, path, _)) => {
                        let name = &path.segments.last().unwrap().ident;

                        format!("impl {name} for {ty}")
                    }
                    None => format!("impl {ty}"),
                }
            }
            _ => "other".to_owned(),
        })
        .collect()
}
