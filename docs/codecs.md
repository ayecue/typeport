# Codecs

typecast encodes the values of [typedef types](schemas.md). Each codec has a runtime per language and generators that
add its encode and decode code to the generated declarations:

| Codec                            | Rust                | TypeScript                  | C#                           |
| -------------------------------- | ------------------- | --------------------------- | ---------------------------- |
| Binary                           | `typecast-binary`   | `@typeport/typecast-binary` | `Typeport.Typecast.Binary`   |
| JSON                             | `typecast-json`     | `@typeport/typecast-json`   | `Typeport.Typecast.Json`     |
| Termbase                         | `typecast-termbase` | none                        | `Typeport.Typecast.Termbase` |
| Stream (records of byte streams) | `typecast-stream`   | `@typeport/typecast-stream` | `Typeport.Typecast.Stream`   |

`typecast-core` (and `@typeport/typecast-core`, `Typeport.Typecast.Core`) contains what they share: the encoding traits,
record envelopes and their errors. `typeport generate` writes the codecs with the declarations, for the codecs a target
lists (`codecs = ["binary", "json", "termbase"]`, see [generation.md](generation.md)); the generators are the
`typecast-*-rs`, `typecast-*-ts` and `typecast-*-cs` crates.

Every codec writes a value at a minor of its schema and reads it at the minor it was written at, so writers and readers
of different minors of one major understand each other: a reader gives a field its data lacks the field's fill or
default ([history.md](history.md#fills)), and a writer fails on a member or variant newer than the minor it writes.
Requirements ([schemas.md](schemas.md#requirements)) are validated on read where the caller requests it, and before
reading unbounded values.

## Binary

The compact positional encoding used by duplex.

- A struct's fields are grouped by the minor that introduced them. Each block starts with flags: one bit per `bool`
  field and per optional or nullable field's presence, in units of the codec's flag width; the present values follow in
  declaration order. A value written at minor `m` has the blocks of minors 0 to `m`.
- `u16`–`u64` are varuints (7 bits per byte, least significant first) and `i16`–`i64` zigzagged varints; `u8` and `i8`
  are one byte. `fixed32`, `fixed64`, `f32` and `f64` are little-endian at their width. A `char` is the varuint of its
  scalar value, a standalone `bool` one byte.
- `string`, `bytes`, `list` and `record` are a varuint length followed by the bytes, items or key and value pairs.
- A union is the varuint index of its variant followed by the variant's payload; an enumeration the varuint value of its
  member.
- `LengthEnvelope` frames each record of a byte stream with a varuint length header.

## JSON

Compact JSON, readable by people and by other tools:

- Fields are keys in camelCase (`max_chars` as `maxChars`), or `@json_name`'s key; the fields of a flattened or extended
  struct share its object. Readers take keys in any order, skip unknown ones unless told to reject them, read the last
  entry of a key given twice as `JSON.parse` does, and also accept a renamed field's previous name.
- Absent optional fields are omitted; `null` is written only for nullable values.
- 64-bit integers are strings, since most JSON readers are exact only up to 2⁵³; other numbers are JSON numbers, and
  `NaN` and infinities can't be written. Integral values written as fractions or exponents read as integers, as with
  `JSON.parse`.
- `bytes` is base64, a `char` a one-character string.
- An enumeration member is its name (or its `@lower_case`, `@kebab_case` or `@json_name` form); a union value is an
  object with one key, the variant's name, whose value is the variant's value or fields (`{"Text":"hi"}`,
  `{"File":{"path":"/log","append":true}}`, `{"Nothing":{}}`).
- Records are objects: string keys as written, enumeration keys by member name.
- Read errors name the path, line and column of the failure (`` `File.apend` at line 1, column 22 ``).
- `NewlineEnvelope` frames each record of a byte stream with a newline footer; compact JSON contains no newline.

## Termbase

A text encoding for channels that carry only printable text, such as a terminal: a value is two texts, its numbers in
decimal separated by commas, and its strings concatenated.

- An integer, a `bool` (0 or 1) or an enumeration member's value is one number. An `f64` is written as the shortest
  decimal that reads back as the same double and read as an integer, a decimal or an exponent form (`1.234568E+010`);
  it is never `NaN` or infinite.
- A struct is its fields in recorded order, a list its count followed by its items, a union value its variant index
  followed by the variant's fields.
- A string is its escaped text in the strings and the text's length in UTF-16 units as a number. Line feed, carriage
  return, BEL, ESC and `~` are written `~n`, `~r`, `~a`, `~e` and `~t`, so a line contains none of the first four and
  every `~` starts an escape.
- A unit list, a list of unsigned integers, is its count of units as a number and its items in the strings as varuints
  of characters U+4000 to U+BFFF, 14 bits per character, least significant first, bit 14 set on all but the last.
- The text doesn't delimit values, so a reader can't skip the fields of a newer minor: a channel carries the writer's
  minor, for example in a header line, and refuses a newer one. A field added after minor 0 needs a fill or a default.

The Rust and C# implementations check each other against the fixtures in
[`libs/typecast/dotnet/typecast-termbase/tests/Fixtures`](../libs/typecast/dotnet/typecast-termbase/tests/Fixtures).

## Streams of records

`typecast-stream` reads and writes records over byte streams with an envelope (`LengthEnvelope`, `NewlineEnvelope` or
another `Envelope`):

- `RecordStream` reads incrementally into reused buffers and yields each complete record, failing on a malformed header
  or a record longer than its limit;
- outbound records reserve the envelope's header bytes in front of the encoded value;
- `ChunkAssembler` joins records that arrive in chunks, with a limit per record and refusal of a record from its first
  chunk.

duplex's stream drivers frame their batches with these envelopes.
