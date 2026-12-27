use std::path::PathBuf;

use duplex_protocol::Definition;
use proc_macro2::TokenStream as TokenStream2;
use typedef_rs::ImportModuleTable;
use typedef_schema::{SchemaLibrary, Version, VersionHistory};

pub(super) const PROTOCOL_SOURCES: &str = r#"
use core 1.0;

protocol Echo = "echo" {
    provider Responder {
        message Ask {
            value: u32,
        } -> u32
        message Notice {
            text: string,
        }
    }

    client Caller {
        message Confirm {
            ok: bool,
        }
    }
}
"#;

pub(super) struct FixtureSupport;

impl FixtureSupport {
    pub fn repository_fixture(name: &str) -> VersionHistory<Definition> {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../tests/duplex/fixtures")
            .join(name);

        VersionHistory::<Definition>::load(&folder)
            .unwrap_or_else(|error| panic!("{} history loads: {error}", folder.display()))
    }

    pub fn from_sources(name: &str, sources: &[(Version, &str)]) -> VersionHistory<Definition> {
        SchemaLibrary::new(Vec::new())
            .build_versions::<Definition>(name, sources)
            .expect("sources build a version history")
    }

    pub fn empty_imports() -> ImportModuleTable {
        ImportModuleTable::new(Vec::<(String, syn::Path)>::new())
    }

    pub fn compact(tokens: &TokenStream2) -> String {
        tokens.to_string().replace(' ', "")
    }

    pub fn assert_valid_rust(tokens: TokenStream2) -> syn::File {
        syn::parse2::<syn::File>(tokens).expect("generated bindings parse as Rust")
    }

    pub fn path(text: &str) -> syn::Path {
        syn::parse_str::<syn::Path>(text).expect("path parses")
    }
}
