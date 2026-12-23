# Schema definitions

A schema folder contains a hand-written `model.schema` and the `.history` folder that records its versions (see
[history.md](history.md)). A schema declares types, constants and tags; a [protocol](protocols.md) uses the same
language for its types and adds messages and peers. Generators read the committed `.history/*.data`, never the model
itself, and use the newest minor of the selected major.

The parser, model and checks are in [`typedef-schema-definition`](../libs/typedef/rs/typedef-schema-definition);
versions, migrations and the commit workflow are in [`typedef-schema`](../libs/typedef/rs/typedef-schema).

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
enum Level {
    Info,
    Warning,
    Error,
}

enum Signal { Hang = 1, Kill = 9 }

union Output {
    Text(string),
    File { path: string, append: bool = false },
    Nothing,
}

struct Scale { units: u32, per: u32 = 1 }
```

## Lexical structure

- **Comments:** `//` starts a comment to the end of the line. `///` starts a documentation line of the item that
  follows it (a type, field, variant, member, constant or tag); generators copy documentation into the generated code.
  `////` starts a plain comment again.
- **Names:** `[A-Za-z_][A-Za-z0-9_]*`. Types, variants and members are PascalCase, fields, tags and import aliases
  snake_case, constants CAPITALIZED_SNAKE_CASE. Generators reserve some names in each language and report them.
- **Text:** `"..."` on one line; `\"` and `\\` are the only escapes.
- **Numbers:** decimal digits, optionally negative and with a fraction (`-1.5`). Sizes take a unit: `B`, `KiB`,
  `MiB` or `GiB` (`64KiB`).
- **Literals:** `true`, `false`, `null`, numbers, texts, names of constants or enumeration members (qualified with an
  import alias, `r.MAX`), lists `[a, b]` and records `{ "key": value }` or `{ Member: value }`.

## Items

A file is a sequence of `use` lines and items in any order. Each item may have documentation lines and tags before it.

| Item | Syntax |
|---|---|
| Import | `use name;`, `use name 2;`, `use name 2.1;`, `use name as alias;` |
| Constant | `const NAME: Type = value;` |
| Tag | `tag name: Type on place, place repeated;` or, for a flag, `tag name on place;` |
| Versioned tag | `const tag name: Type on place;` |
| Struct | `struct Name { field: Type, ... }` or `struct Name extends Parent { ... }` |
| Union | `union Name { Variant, Variant(Type), Variant { field: Type, ... } }` |
| Enumeration | `enum Name { Member, Member = 3, ... }` |

Commas separate fields, variants and members; a trailing comma is allowed.

### Types

| Type | Values |
|---|---|
| `bool`, `char` | A boolean; a Unicode scalar value |
| `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64` | Integers |
| `f32`, `f64` | Floats |
| `fixed32`, `fixed64` | Unsigned integers written at a fixed width |
| `string`, `string<utf8>`, `string<utf16le>` | Unicode text with a [binary encoding](#string-encodings) |
| `bytes` | A byte string |
| `list<T>` | Items of `T` |
| `record<K, V>`, `record<V>` | Entries keyed by `string` (with its requirements) or an enumeration; `record<V>` is `record<string, V>` |
| `Name`, `alias.Name` | A declared type, or one of an import |

- `T?` is nullable. A field `name?: T` is optional: absent is distinct from null.
- `flatten name: Struct` writes the struct's fields into its holder; a flattened field is a struct, neither optional
  nor nullable.
- `struct B extends A` declares the fields of `A` first, then its own, in one layout. A struct extends one struct, which
  can't change in a minor version. Rust structs have every field; TypeScript and C# classes extend the class of `A`.
- A type can't contain itself except through a `list` or `record`.
- A union has at least one variant: a unit variant, one value in parentheses, or fields in braces. An enumeration has at
  least one member; its members have explicit values below 2³², all of them or none, else sequential values from 0.

### String encodings

`string` and `string<utf8>` are identical. Use `string<utf16le>` to select little-endian UTF-16 for a particular
value in the [binary codec](codecs.md#binary). The choice also applies to Duplex payloads. For example:

```text
struct Document {
    title: string,
    body: string<utf16le>(..=4MiB),
    paragraphs: list<string<utf16le>>,
    translations: record<string<utf8>, string<utf16le>>,
}
```

The encoding precedes any requirements. Lengths count UTF-8 bytes for both encodings and `match` sees the same text.
For example, `東` counts as three bytes toward a length limit and takes two payload bytes in UTF-16LE. The generated
application type, JSON and Termbase representations stay the same. Changing an existing value between UTF-8 and
UTF-16LE requires a [new major](history.md#minors-and-majors).

UTF-16LE takes twice as much space for ASCII and less for many Chinese and Japanese characters. Rust transcodes
it to UTF-8 on read. A borrowed Rust view uses `Cow<'a, str>` for such a field and owns the transcoded text.
Choose an encoding based on the content and the peer runtimes.

### Requirements

Types may declare requirements in parentheses after them:

```text
string(1..=32, match "[a-z0-9_]+")
bytes(..=256KiB)
u8(13..=120)
f64(0.0..=1.0)
list<string(..=16)>(..=8)
record<T>(1..)
```

Ranges are `min..=max`, `..=max` or `min..`. Lengths count UTF-8 bytes, items or entries. A string has at most one
length and one `match`. Patterns match the entire string, run in linear time, and their compiled tables are limited to
256 KiB. Requirements apply to present, non-null values and may nest. Codecs that read untrusted input validate them;
requirements don't change a layout.

### Defaults

`name: Type = value` gives a field the value older data and generated constructors use. Defaults are literals,
enumeration members, constants, `null`, lists and records of them, and `{}` for a struct whose fields are all optional
or defaulted. Bytes and unions only take `null`. A defaulted field is neither optional nor flattened.

Constants are booleans, characters, strings, numbers or enumeration members, and can't refer to other constants.

### Imports

`use name;` declares the types, constants and tags of the newest version of the schema folder `name` as if the file
declared them; `use name M;` takes the newest minor of major `M`, and `use name M.m;` the version `M.m`. A snake_case
name reads its kebab-case folder: `use source_map;` reads `source-map/`. `use name as alias;` declares them as
`alias.Name` instead; the alias is snake_case. A file imports one version of a schema, and a name declared twice is an
error unless both declarations come from the same schema version.

Folders are found in the roots of the schema library the definition is loaded with: by default the parent folder of the
importing folder, or the `--root` folders of `typeport`. Committing a version records the version of each import, and an
imported type has the layout of its schema: it is written at the minor of its schema that the importing minor records.
A minor may import a newer minor of the same major of a schema; another major or an older minor requires a new major.

The generated code of an importing schema refers to the imported types and constants where their own schema's code
declares them: the Rust generators a module path per imported schema (`super::limits` by default, see the `modules`
option in [generation.md](generation.md)), the TypeScript generators a `TsImportTable` of modules and the C# generators
a `CsNamespaceTable` of namespaces.

### Tags

A tag is metadata on a type, field, variant or member. Declare each tag with its value type, or without one for a flag,
and the places it may appear: `field`, `struct`, `union`, `variant`, `enum` and `member` (a protocol adds its own
places, see [protocols.md](protocols.md#tags)).

```text
tag alias: string on field, variant repeated;   // more than once on one item
tag hidden on field;                            // a flag
tag range: Range on field;                      // a struct, given field by field

struct Range { min: i32, max: i32 = 100 }
struct Volume { @range(min = -20, max = 20) balance: i32, @range({ min: 0 }) level: i32 }
```

- A value is a literal or constant of the tag's type: a boolean, character, text, number or enumeration member, or a
  struct of such fields, given by name; fields it doesn't name take their defaults.
- An item takes any number of tags in the order written; a tag occurs once per item unless declared `repeated`.
- Ordinary tags aren't part of the layout, the fingerprint or migrations, and may change in any version.
- `const tag` declares a versioned tag, whose values affect generated code; changing its value on a locked version
  requires a new major.

Generated code contains tags as data: Rust through `typedef_core`'s `Metadata::TAGS` and `Metadata::FIELDS`, TypeScript
through each class's static `tags` and `fields` with `Tag.find` and `FieldMetadata.findByTag` from
`@typeport/typedef-core`, and C# through the `Typeport.Typedef.Core.Tags` types.

### The `typedef` schema

`use typedef 1.0;` declares the tags of the generators:

| Tag | Places | Effect |
|---|---|---|
| `@json_name("key")` | field, variant, member | The key or name the JSON codec writes instead of the camelCase or declared one |
| `@lower_case` | enum, union | The JSON codec writes the members or variants in lower case (`MiniScript` as `miniscript`) |
| `@kebab_case` | enum, union | The JSON codec writes them in kebab case (`SetName` as `set-name`) |
| `@overlay` | struct, field | Generates an overlay type (`SettingsOverlay`) whose fields are all optional, to apply partial values onto a value or onto the defaults |

An overlay replaces scalar fields, merges the entries of records, and applies nested overlays to struct fields. A field
tagged `@overlay` has a struct type, nullable or not, and its struct's fields are optional or defaulted.

## Checks

Parsing and checking a model reports the line and column of the first error, such as a name in the wrong case, an
undeclared type or tag, a tag on a place it isn't declared for, a default of the wrong type, a record key that is
neither a string nor an enumeration, a struct that extends or flattens itself, two fields with the same JSON key, or an
enumeration with values on only some members.

## Versions and generation

Each commit of the model records a version; minors only append, everything else is a new major with a migration from the
previous one. [history.md](history.md) describes the rules, the `typeport` commands and the history format;
[codecs.md](codecs.md) the encodings.

[generation.md](generation.md) describes how code is generated: `typeport generate` writes TypeScript, C# and Rust
files, which projects check in. A target without codecs declares the types alone; `codecs = ["binary", "json",
"termbase"]` adds the codecs.
