use crate::support::{SETTINGS, declare, find_position};

#[test]
fn should_write_constants_before_types() {
    let text = declare(SETTINGS);

    assert!(
        find_position(&text, "public const uint MAX_CHARS = 160000u;")
            < find_position(&text, "public enum Level : uint")
    );
}

#[test]
fn should_give_trailing_omittable_parameters_their_defaults() {
    let text = declare(SETTINGS);

    assert!(text.contains(
        "public Settings(string name = \"tool\", uint maxChars = 160000u, Level? level = default)"
    ));
    assert!(text.contains("public Level? Level { get; }"));
}

#[test]
fn should_preserve_the_integer_type_of_a_boxed_tag_value() {
    let text = declare("tag port: u16 on field; struct Service { @port(41741) host: string }");

    assert!(
        text.contains(r#"Tags.Tag("port", (ushort)(41741))"#),
        "{text}"
    );
}

#[test]
fn should_write_the_codec_members_of_a_struct_in_its_codec_class() {
    let text = declare(SETTINGS);
    let settings = &text[find_position(&text, "public sealed class Settings")..];
    let codec = &settings[find_position(settings, "public static class SettingsCodec")..];

    assert!(
        !settings[..find_position(settings, "public static class SettingsCodec")]
            .contains("// codec")
    );
    assert!(codec.starts_with("public static class SettingsCodec\n{\n    // codec of Settings\n"));
}

#[test]
fn should_write_the_codec_members_of_a_variant_in_a_class_inside_the_codec_class_of_its_union() {
    let text = declare(SETTINGS);
    let output = &text[find_position(&text, "public abstract class Output")..];
    let codec_start = find_position(output, "public static class OutputCodec");
    let codec = &output[codec_start..];

    assert!(!output[..codec_start].contains("// codec"));
    assert!(output.contains("public string Value { get; }"));
    assert!(output.contains("public Nothing() { }"));
    assert!(
        find_position(codec, "// codec of Output")
            < find_position(
                codec,
                "private static class TextCodec\n    {\n        // codec of Text"
            )
    );
}

#[test]
fn should_name_a_variant_write_or_read() {
    let text = declare(
        r"
union Progress {
    Write { path: string },
    Read,
}
",
    );

    assert!(text.contains("public sealed class Write : Progress"));
    assert!(text.contains("private static class WriteCodec"));
    assert!(text.contains("private static class ReadCodec"));
}

#[test]
fn should_name_a_property_write_or_read() {
    let text = declare("struct Access { write: bool, read: bool }");

    assert!(text.contains("public bool Write { get; }"));
    assert!(text.contains("public bool Read { get; }"));
}

#[test]
fn should_write_the_enum_type_of_an_enumeration_in_its_static_class() {
    let text = declare(SETTINGS);
    let level = &text[text.find("public static class LevelCodec").unwrap()..];

    assert!(level.contains("new global::Typeport.Typedef.Core.Tags.MemberType(\"Error\", 1u, "));
    assert!(find_position(level, "EnumType") < find_position(level, "// codec of Level"));
}

#[test]
fn should_not_hoist_collection_defaults_with_mutable_nested_values() {
    let text = declare(
        r#"
struct Defaults {
    labels: list<string> = ["a", "b"],
    matrix: list<list<u32>> = [[1]],
    groups: record<string, list<u32>> = { "k": [1] },
    empty_groups: record<string, list<u32>> = {},
}
"#,
    );

    assert!(text.contains("private static readonly"));
    assert!(text.contains("defaultLabels"));
    assert!(text.contains("defaultEmptyGroups"));
    assert!(!text.contains("defaultMatrix"));
    assert!(!text.contains("defaultGroups"));
}
