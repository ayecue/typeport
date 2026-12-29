# Schema definitions

A schema folder contains a `model.schema`, which you edit, and a `.history` folder with its recorded versions ([history.md](history.md)). A schema declares types, constants and tags. [Protocols](protocols.md) use the same language and add peers and messages.

```text
use typedef 1.0;
use limits;
use ruler 1 as r;

/// Characters per line.
const MAX_CHARS: u32 = 160000;

tag scale: Scale on field;
const tag message_id: u32 on struct;

/// Settings of a tool.
@message_id(7)
struct Settings {
    name: string(1..=32, match "[a-z0-9_]+"),
    max_chars: u32(1000..=160000) = MAX_CHARS,
    level: Level = Info,
    aliases?: record<string(1..=8), list<string>>,
    line_limits: LineLimits? = null,
    @scale(units = 256, per = 360) ratio: f64 = 0.5,
    ruler: r.Ruler = {},
}

@lower_case
enum Level { Info, Warning, Error }

enum Signal { Hang = 1, Kill = 9 }

union Output {
    Text(string),
    File { path: string, append: bool = false },
    Nothing,
}

struct Scale { units: u32, per: u32 = 1 }
```

## Lexical structure

- **Comments:** `//` starts a comment. `///` documents the next item and is copied into generated code. `////` starts a plain comment.
- **Names:** types, variants and members are PascalCase; fields, tags and import aliases snake_case; constants CAPITALIZED_SNAKE_CASE.
- **Strings:** `"..."` on one line, with the escapes `\"` and `\\`.
- **Numbers:** decimal, with an optional sign and fraction (`-1.5`). Sizes accept `B`, `KiB`, `MiB` and `GiB`.
- **Literals:** `true`, `false`, `null`, numbers, strings, constants, enumeration members, lists `[a, b]` and maps `{ "key": value }` or `{ Member: value }`. Prefix imported constants with their alias: `r.MAX`.

## Items

Items may appear in any order. Commas separate fields, variants and members; a trailing comma is allowed.

| Item          | Syntax                                                                         |
| ------------- | ------------------------------------------------------------------------------ |
| Import        | `use name;`, `use name 2;`, `use name 2.1;`, `use name as alias;`              |
| Constant      | `const NAME: Type = value;`                                                    |
| Tag           | `tag name: Type on place, place repeated;`, or `tag name on place;` for a flag |
| Versioned tag | `const tag name: Type on place;`                                               |
| Struct        | `struct Name { field: Type }`, `struct Name extends Parent { field: Type }`    |
| Union         | `union Name { Variant, Variant(Type), Variant { field: Type } }`               |
| Enumeration   | `enum Name { Member, Member }`, `enum Name { Member = 1, Member = 3 }`         |

### Types

| Type                                                 | Values                                                              |
| ---------------------------------------------------- | ------------------------------------------------------------------- |
| `bool`, `char`                                       | Boolean; Unicode scalar value                                       |
| `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64` | Integers                                                            |
| `f32`, `f64`                                         | Floats                                                              |
| `fixed32`, `fixed64`                                 | Unsigned integers with a fixed encoded width                        |
| `string`, `string<utf8>`, `string<utf16le>`          | Text; see [String encodings](#string-encodings)                     |
| `bytes`                                              | Byte string                                                         |
| `list<T>`                                            | Items of `T`                                                        |
| `record<K, V>`, `record<V>`                          | Entries with `string` or enumeration keys; `K` defaults to `string` |
| `Name`, `alias.Name`                                 | Declared or imported type                                           |

- `T?` is nullable. `name?: T` is optional. An absent field is distinct from `null`.
- `flatten name: Struct` adds the struct's fields to the containing struct. The field can't be optional, nullable or defaulted.
- `struct B extends A` places the fields of `A` before those of `B`. Rust structs contain all fields; TypeScript and C# classes extend the class of `A`.
- A type can contain itself only through a `list` or `record`.
- Unions need 1 to 256 variants; enumerations need at least one member.
- Enumeration values are unique and below 2³². Assign a value to every member, or to none for sequential values from 0.
- TypeScript represents 64-bit integers as `bigint` and `bytes` as `Uint8Array`.

### String encodings

The type selects the encoding used by the [binary codec](codecs.md#binary), including in Duplex payloads. `string` is the same as `string<utf8>`; `string<utf16le>` is little-endian UTF-16.

```text
struct Document {
    title: string,
    body: string<utf16le>(..=4MiB),
    translations: record<string, string<utf16le>>,
}
```

Generated application types, JSON and Termbase are the same for both encodings. Length requirements always count UTF-8 bytes: `東` counts as three bytes and takes two in UTF-16LE.

UTF-16LE doubles the size of ASCII text and reduces the size of most Chinese and Japanese text. Rust transcodes it to UTF-8 when reading, so borrowed views use `Cow<'a, str>`. Changing the encoding requires a [new major](history.md#minors-and-majors).

### Requirements

```text
string(1..=32, match "[a-z0-9_]+")
bytes(..=256KiB)
u8(13..=120)
f64(0.0..=1.0)
list<string(..=16)>(..=8)
record<u32>(1..)
```

- Ranges are `min..=max`, `..=max` or `min..`.
- Lengths count UTF-8 bytes, bytes, items or entries.
- A string accepts one length and one `match`. The pattern must match the entire string. Matching takes linear time; compiled patterns are limited to 256 KiB, and assertions such as `\b` are rejected.
- Requirements apply to present, non-null values. Inside declared types, integer ranges and length bounds also specialize the [binary encoding](codecs.md#binary) and participate in protocol fingerprints. Changing any requirement requires a new major.

### Defaults

`name: Type = value` sets the value used by generated constructors and for data that lacks the field.

- Scalars, strings and enumeration members accept literals and constants.
- Lists and records accept literals of these values.
- Structs accept `{}` if every field is optional or defaulted.
- `bytes` and unions accept only `null`, on a nullable field.
- Optional and flattened fields can't have defaults.

Constants are booleans, characters, strings, numbers or enumeration members. A constant can't refer to another constant.

### Imports

| Import          | Version                 |
| --------------- | ----------------------- |
| `use name;`     | Newest                  |
| `use name 2;`   | Newest minor of major 2 |
| `use name 2.1;` | 2.1                     |

An import declares the schema's types, constants and tags in the file, or as `alias.Name` with `as alias`. A file can import one version of each schema. Duplicate names are errors unless both come from the same schema version. Circular imports are errors.

`use source_map;` reads the folder `source-map`. Folders are searched next to the importing folder, or in the `--root` folders. The first match that contains a `model.schema` is used.

A commit records the version of each import. Imported types are encoded at the recorded minor of their own schema. A minor can move an import to a newer minor of the same major; other import changes require a new major.

Generated code refers to the imported schema's generated module or namespace, so generate the imported schemas too. See the `modules`, `file` and `namespace` options in [generation.md](generation.md#languages).

### Tags

Tags attach metadata to `field`, `struct`, `union`, `variant`, `enum` and `member` items. [Protocols](protocols.md#tags) add two places.

```text
tag alias: string on field, variant repeated;
tag hidden on field;
tag range: Range on field;

struct Range { min: i32, max: i32 = 100 }
struct Volume {
    @range(min = -20, max = 20) balance: i32,
    @range({ min: 0 }) @hidden level: i32,
}
```

- Tag values are booleans, characters, strings, numbers, enumeration members, or structs of these types.
- Struct values name their fields. Omitted fields use their defaults.
- A tag can occur once per item unless declared `repeated`.
- Ordinary tags can change in any version, including locked ones.
- `const tag` values are versioned. Adding, changing or removing one on an existing item requires a new major.

Generated code exposes tags as data:

| Language   | API                                                                                              |
| ---------- | ------------------------------------------------------------------------------------------------ |
| Rust       | `Metadata::TAGS` and `Metadata::FIELDS` of `typedef_core`                                        |
| TypeScript | Static `tags` and `fields`; `Tag.find` and `FieldMetadata.findByTag` of `@typeport/typedef-core` |
| C#         | Types in `Typeport.Typedef.Core.Tags`                                                            |

### The `typedef` schema

`use typedef 1.0;` declares these versioned tags:

| Tag                 | Places                 | Effect                                                                              |
| ------------------- | ---------------------- | ----------------------------------------------------------------------------------- |
| `@json_name("key")` | field, variant, member | Sets the JSON name                                                                  |
| `@lower_case`       | enum, union            | Writes JSON names in lower case: `MiniScript` as `miniscript`                       |
| `@kebab_case`       | enum, union            | Writes JSON names in kebab case: `SetName` as `set-name`                            |
| `@overlay`          | struct, field          | Generates `<Struct>Overlay`, a partial value to apply to the struct or its defaults |

All fields of an overlay are optional, except flattened ones. Applying an overlay replaces fields, merges the entries of non-optional records and applies nested overlays to struct fields. `@overlay` on a field requires a struct type. An optional or nullable struct field inside an overlaid struct requires a struct whose fields are all optional or defaulted.
