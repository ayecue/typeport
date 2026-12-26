use typedef_schema::{Schema, SchemaLibrary, Version, VersionHistory};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_rs::{RsGenerator, RsOptions};

use super::BinaryFixture;

const FIRST_VERSION: &str = "
use typedef 1.0;

enum Tag { Alpha = 1, Beta = 2 }

struct Entry {
    label: string(1..=16),
    tag: Tag,
}

struct Marker {
    level: u8(1..=9),
}

struct Catalog {
    names: record<string, string>,
    pages: list<string>,
}

struct Node {
    name: string,
    children: list<Node>(..=2),
    links: record<string<utf16le>, Node>,
}

struct Containers {
    entries: list<Entry>(1..=4),
    unbounded: list<Entry>,
    optional_entries: list<Entry?>(..=4),
    tags: list<Tag>(..=4),
    markers: list<Marker>(..=4),
    by_name: record<string<utf16le>(1..=8), Entry>(..=2),
    by_tag: record<Tag, string<utf16le>(1..=8)>(..=2),
    marked_tags: record<Tag, Marker>,
    catalogs: record<string<utf16le>, Catalog>,
    groups: record<string<utf16le>, list<Entry?>(1..=2)>(..=2),
    matrix: list<list<Entry>(..=2)>(..=2),
    layers: list<record<string<utf16le>, Entry?>>,
    nullable: list<Entry>(..=2)?,
    omitted?: record<Tag, Entry?>?,
    tree: Node,
}

union Payload {
    Empty,
    One(Entry),
    Optional(Entry?),
    Listed(list<Entry?>(..=2)),
    Indexed(record<string<utf16le>(1..=8), Entry>),
    Many {
        entries: list<Entry>(..=8),
        lookup: record<Tag, Entry>(..=4),
        optional: Entry?,
    },
    Nested(list<Containers>),
}
";

pub struct NestedFixture {
    versions: VersionHistory<Schema>,
}

impl NestedFixture {
    pub fn load() -> Self {
        let second_version = FIRST_VERSION
            .replace("Beta = 2 }", "Beta = 2, Gamma = 3 }")
            .replace(
                "    tag: Tag,\n",
                "    tag: Tag,\n    note?: string<utf16le>,\n",
            );
        let versions = SchemaLibrary::new(Vec::new())
            .build_versions::<Schema>(
                "nested",
                &[
                    (Version::new(1, 0), FIRST_VERSION),
                    (Version::new(1, 1), &second_version),
                ],
            )
            .expect("the nested schema parses");

        Self { versions }
    }

    pub fn generate_definition(&self) -> String {
        Self::generate_schema(&self.create_module())
    }

    pub fn generate_integrated_codec(&self) -> String {
        Self::generate_schema(&self.create_module().with_codecs(CodecSet::new(["binary"])))
    }

    pub fn generate_standalone_codec(&self) -> String {
        RsGenerator
            .generate_binary_codec(
                &self.create_module(),
                "crate::support::nested::definition",
                &RsOptions::default(),
            )
            .expect("the standalone codec generates")
            .text
    }

    pub fn assert_up_to_date(name: &str, contents: &str) {
        BinaryFixture::in_folder("nested", name).assert_up_to_date(contents);
    }

    fn create_module(&self) -> SchemaModule<'_> {
        let version = self
            .versions
            .latest()
            .expect("the nested schema has a version");

        SchemaModule::new(
            ModuleName::new("nested"),
            &version.definition,
            &version.additions,
            format!("nested {}", version.version),
        )
        .with_encoding_revision(version.encoding_revision)
    }

    fn generate_schema(module: &SchemaModule<'_>) -> String {
        RsGenerator
            .generate_schema(module, &RsOptions::default())
            .expect("the nested schema generates")
            .remove(0)
            .text
    }
}
