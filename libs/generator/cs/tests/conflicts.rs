use std::collections::BTreeMap;
use std::path::PathBuf;

use typedef_test_support::TempRoot;
use typeport_generator_core::{CodecSet, Definition, GeneratorRegistry, Role, Target};
use typeport_generator_cs::CsGenerator;

struct CsWorkspace {
    root: TempRoot,
    registry: GeneratorRegistry,
}

impl CsWorkspace {
    fn new() -> Self {
        Self {
            root: TempRoot::new(env!("CARGO_TARGET_TMPDIR")),
            registry: GeneratorRegistry::default().with_language(CsGenerator),
        }
    }

    fn add_schema(&self, name: &str, source: &str) -> PathBuf {
        self.root.record_schema(name, &[("1.0", source)])
    }

    fn add_protocol(&self, name: &str, imports: &str, field: &str, declarations: &str) -> PathBuf {
        let source = format!(
            r#"use core 1.0;
{imports}
protocol Service = "service" {{
    provider Server {{ message Submit {{ {field} }} }}
    client User {{}}
}}
{declarations}
"#
        );

        self.root
            .record_model::<Definition>(name, &[("1.0", &source)])
    }

    fn generate(&self, folders: Vec<PathBuf>, namespace: Option<&str>) -> BTreeMap<String, String> {
        let mut target = Target::new("cs", folders, PathBuf::from("out"));

        target.role = Some(Role::Client);
        target.codecs = CodecSet::new(["binary"]);
        if let Some(namespace) = namespace {
            target
                .insert_option(&format!("namespace = {namespace:?}"))
                .expect("valid namespace option");
        }

        self.registry
            .generate(&target)
            .expect("C# generation succeeds")
            .into_iter()
            .map(|file| {
                let name = file
                    .path
                    .file_name()
                    .expect("file name")
                    .to_string_lossy()
                    .into_owned();

                (name, file.text)
            })
            .collect()
    }

    fn assert_rejection(&self, folder: PathBuf, reason: &str) {
        let mut target = Target::new("cs", vec![folder], PathBuf::from("out"));

        target.role = Some(Role::Client);

        let error = self
            .registry
            .generate(&target)
            .expect_err("expected C# conflict error")
            .to_string();

        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn should_resolve_direct_imports_without_reserving_unused_codecs() {
    let workspace = CsWorkspace::new();

    let other2 = workspace.add_schema("other2", "struct Used {} struct Unused {}");
    let tr_leaf = workspace.add_schema("tr-leaf", "struct Leaf {}");
    let tr_mid = workspace.add_schema("tr-mid", "use tr_leaf; struct Mid { leaf: Leaf }");
    let tr_top = workspace.add_schema(
        "tr-top",
        "use tr_mid as model; struct Top { middle: model.Mid }",
    );
    let sample = workspace.add_protocol(
        "sample",
        "use other2; use tr_mid;",
        "first: Used, second: Mid",
        "struct UnusedCodec {}",
    );
    let qualified = workspace.add_protocol(
        "qualified",
        "use tr_mid as model; use other2 as data;",
        "item: model.Mid, reply: Reply",
        "union Reply { Used(data.Used), }",
    );

    let files = workspace.generate(
        vec![sample, qualified, tr_leaf, tr_mid, tr_top, other2],
        Some("Tests.{Name}"),
    );

    let sample_text = &files["Sample.Client.g.cs"];

    assert!(sample_text.contains("using global::Tests.TrMid;"));
    assert!(!sample_text.contains("TrLeaf"));
    assert!(sample_text.contains("class UnusedCodec"));
    assert!(sample_text.contains("UsedCodec.Write("));
    assert!(files["TrMid.g.cs"].contains("using Tests.TrLeaf;"));
    assert!(files["TrTop.g.cs"].contains("using Model = Tests.TrMid;"));
    assert!(files["Qualified.Client.g.cs"].contains("using Model = global::Tests.TrMid;"));
}

#[test]
fn should_reject_cs_import_and_identifier_conflicts() {
    let workspace = CsWorkspace::new();

    workspace.add_schema("other", "struct Used {}");
    workspace.add_schema("conflict", "struct UsedCodec {}");

    let ambiguous =
        workspace.add_protocol("ambiguous", "use other; use conflict;", "item: Used", "");
    let roles = workspace.add_schema("roles", "struct Client {}");
    let invalid = workspace.add_schema("invalid", "struct Text {} union Reply { Text(Text), }");
    let aliased = workspace.add_protocol(
        "aliased",
        "use other as foo;",
        "item: foo.Used",
        "struct Foo {}",
    );
    let shadow = workspace.add_protocol(
        "shadow",
        "use other;",
        "item: list<Used>",
        "struct UsedCodec {}",
    );
    let variant = workspace.add_protocol(
        "variant",
        "",
        "item: Reply",
        "struct Text {} union Reply { Text(Text), }",
    );
    let pattern = workspace.add_protocol(
        "pattern",
        "",
        "item: Patterns",
        r#"struct Patterns { text: string(match "^[a-z]+$"), }"#,
    );
    let collision = workspace.add_protocol("collision", "use roles;", "item: Client", "");
    let enclosing = workspace.add_protocol(
        "enclosing",
        "use other as generated;",
        "item: generated.Used",
        "",
    );
    let local = workspace.add_protocol(
        "local",
        "use other as user_channel;",
        "item: user_channel.Used",
        "",
    );
    let imported = workspace.add_protocol("imported", "use invalid as api;", "item: api.Reply", "");
    let sibling = workspace.add_protocol(
        "sibling",
        "",
        "item: Reply",
        "struct Text {} union Reply { Text, Other(list<Text>), }",
    );

    workspace.assert_rejection(aliased, "`Foo`");
    workspace.assert_rejection(ambiguous, "ambiguous C# import `UsedCodec`");
    workspace.assert_rejection(shadow, "`UsedCodec`");
    workspace.assert_rejection(variant, "variant `Text` of `Reply`");
    workspace.assert_rejection(pattern, "`Patterns`");
    workspace.assert_rejection(collision.clone(), "`Generated.Client`");
    workspace.assert_rejection(enclosing, "alias `Generated`");
    workspace.assert_rejection(local, "`UserChannel`");
    workspace.assert_rejection(imported, "variant `Text` of `api.Reply`");
    workspace.assert_rejection(sibling, "variant `Text` of `Reply`");
    workspace.assert_rejection(invalid, "variant `Text` of `Reply`");

    let generated = workspace.generate(vec![collision, roles], Some("Tests.{Name}"));

    assert!(generated.contains_key("Collision.Client.g.cs"));
    assert!(generated.contains_key("Roles.g.cs"));
}
