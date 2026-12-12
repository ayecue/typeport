use crate::support::{SETTINGS, declare, find_position};

#[test]
fn should_declare_constants_before_types() {
    let text = declare(SETTINGS);

    assert!(
        find_position(&text, "export const MAX_CHARS = 16e4;")
            < find_position(&text, "export enum Level")
    );
}

#[test]
fn should_store_struct_fields_with_their_defaults() {
    let text = declare(SETTINGS);

    assert!(text.contains("export class Settings {"));
    assert!(text.contains("maxChars: body.maxChars ?? 16e4"));
    assert!(text.contains("get level(): Level | undefined {"));
    assert!(text.contains("export interface Init {"));
}

#[test]
fn should_add_codec_members_after_the_getters() {
    let text = declare(SETTINGS);
    let settings = &text[text.find("export class Settings").unwrap()..];

    assert!(
        find_position(settings, "get level()")
            < find_position(settings, "static readonly codec = \"Settings\";")
    );
}

#[test]
fn should_declare_a_class_for_each_variant() {
    let text = declare(SETTINGS);

    assert!(text.contains("export abstract class Output {"));
    assert!(text.contains("export class Text extends Output {"));
    assert!(text.contains("get value(): string {"));
    assert!(text.contains("export class File extends Output {"));
    assert!(text.contains("static readonly codec = \"Nothing\";"));
}

#[test]
fn should_put_codec_functions_before_the_tag_tables_of_an_enumeration() {
    let text = declare(SETTINGS);
    let level = &text[text.find("export namespace Level").unwrap()..];

    assert!(
        find_position(level, "export const codec = \"Level\";")
            < find_position(level, "export const tags")
    );
    assert!(level.contains("name: \"Error\",\n    value: 1,"));
}
