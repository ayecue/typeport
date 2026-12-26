#![cfg(feature = "cs")]

#[path = "support/cs.rs"]
mod support;

use std::fs;
use std::path::Path;
use std::process::Command;

use support::CsProject;

#[test]
fn should_resolve_direct_imports_without_reserving_unused_codecs() {
    let project = CsProject::new("cs-imports");

    project.add_schema("other2", "struct Used {} struct Unused {}");
    project.add_schema("tr-leaf", "struct Leaf {}");
    project.add_schema("tr-mid", "use tr_leaf; struct Mid { leaf: Leaf }");
    project.add_schema(
        "tr-top",
        "use tr_mid as model; struct Top { middle: model.Mid }",
    );
    project.add_protocol(
        "sample",
        "use other2; use tr_mid;",
        "first: Used, second: Mid",
        "struct UnusedCodec {}",
    );
    project.add_protocol(
        "qualified",
        "use tr_mid as model; use other2 as data;",
        "item: model.Mid, reply: Reply",
        "union Reply { Used(data.Used), }",
    );
    project.run(&[
        "generate",
        "cs",
        "sample",
        "qualified",
        "tr-leaf",
        "tr-mid",
        "tr-top",
        "other2",
        "--role",
        "client",
        "--codec",
        "binary",
        "--option",
        "namespace=Tests.{Name}",
    ]);

    let text = project.read("Sample.Client.g.cs");

    assert!(text.contains("using global::Tests.TrMid;"));
    assert!(!text.contains("TrLeaf"));
    assert!(text.contains("class UnusedCodec"));
    assert!(text.contains("UsedCodec.Write("));
    assert!(project.read("TrMid.g.cs").contains("using Tests.TrLeaf;"));
    assert!(
        project
            .read("TrTop.g.cs")
            .contains("using Model = Tests.TrMid;")
    );
    assert!(
        project
            .read("Qualified.Client.g.cs")
            .contains("using Model = global::Tests.TrMid;")
    );
}

#[test]
fn should_reject_cs_conflicts_without_a_panic_or_partial_output() {
    let project = CsProject::new("cs-conflicts");

    project.add_schema("other", "struct Used {}");
    project.add_schema("conflict", "struct UsedCodec {}");
    project.add_protocol("ambiguous", "use other; use conflict;", "item: Used", "");
    project.add_schema("roles", "struct Client {}");
    project.add_schema("invalid", "struct Text {} union Reply { Text(Text), }");
    project.add_protocol(
        "aliased",
        "use other as foo;",
        "item: foo.Used",
        "struct Foo {}",
    );
    project.add_protocol(
        "shadow",
        "use other;",
        "item: list<Used>",
        "struct UsedCodec {}",
    );
    project.add_protocol(
        "variant",
        "",
        "item: Reply",
        "struct Text {} union Reply { Text(Text), }",
    );
    project.add_protocol(
        "pattern",
        "",
        "item: Patterns",
        r#"struct Patterns { text: string(match "^[a-z]+$"), }"#,
    );
    project.add_protocol("collision", "use roles;", "item: Client", "");
    project.add_protocol(
        "enclosing",
        "use other as generated;",
        "item: generated.Used",
        "",
    );
    project.add_protocol(
        "local",
        "use other as user_channel;",
        "item: user_channel.Used",
        "",
    );
    project.add_protocol("imported", "use invalid as api;", "item: api.Reply", "");
    project.add_protocol(
        "sibling",
        "",
        "item: Reply",
        "struct Text {} union Reply { Text, Other(list<Text>), }",
    );
    project.assert_rejection("aliased", "`Foo`");
    project.assert_rejection("ambiguous", "ambiguous C# import `UsedCodec`");
    project.assert_rejection("shadow", "`UsedCodec`");
    project.assert_rejection("variant", "variant `Text` of `Reply`");
    project.assert_rejection("pattern", "`Patterns`");
    project.assert_rejection("collision", "`Generated.Client`");
    project.assert_rejection("enclosing", "alias `Generated`");
    project.assert_rejection("local", "`UserChannel`");
    project.assert_rejection("imported", "variant `Text` of `api.Reply`");
    project.assert_rejection("sibling", "variant `Text` of `Reply`");
    project.assert_rejection("invalid", "variant `Text` of `Reply`");
    project.run(&[
        "generate",
        "cs",
        "collision",
        "roles",
        "--role",
        "client",
        "--codec",
        "binary",
        "--option",
        "namespace=Tests.{Name}",
    ]);
}

#[test]
fn should_generate_the_two_roles_together_and_check_before_writing() {
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cs-roles");
    let protocol = Path::new(env!("DUPLEX")).join("fixtures/calculator");
    let config = project.join("typeport.toml");
    let target = |role: &str| {
        format!(
            "[[target]]\nlanguage = \"cs\"\nfolders = [{protocol:?}]\noutput = \"generated\"\nmajor = 1\nrole = \"{role}\"\n[target.options]\nnamespace = \"Game.{{Name}}\"\n"
        )
    };
    let generate = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_typeport"))
            .current_dir(&project)
            .arg("generate")
            .args(flags)
            .output()
            .unwrap()
    };

    let _ = fs::remove_dir_all(&project);

    fs::create_dir_all(&project).unwrap();
    fs::write(&config, target("client") + &target("provider")).unwrap();

    let output = generate(&[]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for role in ["Client", "Provider"] {
        let file = project.join(format!("generated/Calculator.{role}.g.cs"));
        let text = fs::read_to_string(file).unwrap();

        assert!(text.contains(&format!("namespace Game.Calculator.{role};")));
        assert!(text.contains(&format!("Generated{role}Code_1_0")));
        assert!(text.contains("GeneratedCode_1_0"));
        assert!(text.contains("public Add(long a, long b)"));
    }

    assert!(generate(&["--check"]).status.success());

    let migration = generate(&["--migrations"]);

    assert!(!migration.status.success());
    assert!(String::from_utf8_lossy(&migration.stderr).contains("has no migrations"));

    let conflict = generate(&["--option", "protocol_file=both.g.cs"]);

    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("conflicting output"));
    assert!(!project.join("generated/both.g.cs").exists());
}
