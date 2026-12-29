# Codecs

Typecast encodes the types declared in [schemas](schemas.md). Select codecs with the `codecs` key of a [generation target](generation.md#typeporttoml).

| Codec                                 | Rust                | TypeScript                  | C#                           |
| ------------------------------------- | ------------------- | --------------------------- | ---------------------------- |
| Binary                                | `typecast-binary`   | `@typeport/typecast-binary` | `Typeport.Typecast.Binary`   |
| JSON                                  | `typecast-json`     | `@typeport/typecast-json`   | `Typeport.Typecast.Json`     |
| Termbase                              | `typecast-termbase` |                             | `Typeport.Typecast.Termbase` |
| [Record streams](#streams-of-records) | `typecast-stream`   | `@typeport/typecast-stream` | `Typeport.Typecast.Stream`   |

The `typecast-core` package of each language contains the shared interfaces and errors. GreyScript modules use Termbase.

Values are written and read at a minor of their schema. When a value lacks a field added later, readers use the field's [fill](history.md#fills) or default, or leave an optional field absent. Writers reject variants and members that the selected minor doesn't declare.

[Requirements](schemas.md#requirements) are checked when the caller enables validation. Termbase doesn't support them.

## Binary

Duplex uses this codec (encoding revision `1`).

| Value                              | Encoding                                                                                                            |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| `u8`, `i8`                         | One byte                                                                                                            |
| `u16`, `u32`, `u64`                | Canonical MSB-unary prefix varint with little-endian tail (1 to 9 bytes)                                            |
| `i16`, `i32`, `i64`                | Zigzag + prefix varint                                                                                              |
| `fixed32`, `fixed64`, `f32`, `f64` | Little-endian, fixed width                                                                                          |
| `bool`                             | One bit in a struct's flags (2 bits for `x?: bool?`); bit-packed in lists; otherwise one byte                       |
| `char`                             | Prefix varint of the scalar value                                                                                   |
| `string<utf8>`, `bytes`            | Prefix varint byte length, then the bytes                                                                           |
| `string<utf16le>`                  | Prefix varint UTF-16 code-unit count, then little-endian UTF-16 code units                                          |
| `list<bool>`, `list<bool?>`        | Prefix varint count, then bit-packed items (1 bit per `bool`, 2 bits per `bool?`, LSB-first)                        |
| `list<T?>`                         | Prefix varint count, presence bitset (1 bit per item, LSB-first), then the present items                            |
| `list<T>`, `record`                | Prefix varint count, then the items or the key and value pairs                                                      |
| Union                              | Fixed-width 0-based variant index (`0` bytes for 1 variant, `u8` for 2–256), then the payload                       |
| Enumeration                        | Fixed-width 0-based member ordinal (`0` bytes for 1 member, `u8` for 2–256, `u16` LE for 257–65536, `u32` LE above) |

A struct contains one block for each minor that added fields, ordered by minor ascending up to the minor being written. Local `flatten` structs merge directly into the enclosing struct's blocks and flag headers. Each block starts with flag bytes (bits for `bool` values, optional/nullable presence, 2-bit `x?: bool?`, and small range-packed integers), followed by required fixed-width prefix fields and then the remaining fields in declaration order. Readers reject unused flag bits and non-canonical presence combinations.

Inside declared types (structs, union variants and message bodies), range and length [requirements](schemas.md#requirements) specialize the wire encoding:

- **Bounded integers:** single-value ranges encode in 0 bytes; required integer fields with 2–16 values pack into 1–4 bits of the struct's flag header; ranges spanning at most 256 or 65536 values encode as an offset `u8` or `u16` LE; non-negative or non-positive ranges use an unsigned or negated prefix varint instead of zigzag.
- **Bounded lengths:** exact lengths omit the prefix (0 bytes); ranges spanning at most 256 or 65536 encode as an offset `u8` or `u16` LE; nonzero minimums subtract the minimum before varint encoding.

Strings use the [encoding of their type](schemas.md#string-encodings). UTF-16LE has no byte order mark; a leading U+FEFF is data. For example, `🙂` is `04 f0 9f 99 82` in UTF-8 and `02 3d d8 42 de` in UTF-16LE. Malformed text, including odd byte counts, non-canonical varints and unpaired surrogates, is always rejected.

## JSON

The output is compact JSON without newlines.

| Value                   | Encoding                                                                                                                  |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Struct                  | Object with camelCase keys, or `@json_name`; flattened and inherited fields share the object                              |
| Absent optional field   | Omitted                                                                                                                   |
| `u64`, `i64`, `fixed64` | String, because many JSON readers lose precision above 2⁵³                                                                |
| Other numbers           | Number; `NaN` and infinities are errors                                                                                   |
| `bytes`                 | Base64 string                                                                                                             |
| `char`                  | One-character string                                                                                                      |
| Enumeration             | Member name                                                                                                               |
| Union                   | Object with the variant name as its only key: `{"Text":"hi"}`, `{"File":{"path":"/log","append":true}}`, `{"Nothing":{}}` |
| Record                  | Object with string keys or member names                                                                                   |

Readers:

- accept keys in any order, use the last duplicate and accept the previous name of a renamed field;
- ignore unknown keys unless configured to reject them;
- accept whole numbers written as fractions or exponents, such as `1.0` and `1e3`, for integers up to 32 bits;
- reject nesting deeper than 256 levels;
- report the path, line and column of an error: `` `File.apend` at line 1, column 22 ``.

## Termbase

Termbase carries values over text-only channels such as terminals. A value consists of two texts: comma-separated decimal numbers, and concatenated strings.

| Value                                     | Numbers                                                   | Strings                                               |
| ----------------------------------------- | --------------------------------------------------------- | ----------------------------------------------------- |
| Integer                                   | The value                                                 |                                                       |
| `bool`                                    | `0` or `1`                                                |                                                       |
| Enumeration                               | Member value                                              |                                                       |
| `f64`                                     | Shortest decimal that preserves the value; must be finite |                                                       |
| `string`                                  | Length of the escaped text in UTF-16 units                | Escaped text                                          |
| Nullable                                  | `0`, or `1` and the value                                 | The value's strings                                   |
| List                                      | Count, then the items                                     | The items' strings                                    |
| `@unit_list` list of `u8`, `u16` or `u32` | Count of characters                                       | Varuints of characters U+4000 to U+BFFF, 14 bits each |
| Struct                                    | Fields in declaration order                               | The fields' strings                                   |
| Union                                     | Variant index, then the payload                           | The payload's strings                                 |

Declare the tag as `tag unit_list on field;`. The escapes are `~n` (line feed), `~r` (carriage return), `~a` (BEL), `~e` (ESC) and `~t` (`~`). Readers also accept floats with an exponent, such as `1.234568E+010`.

Readers can't skip unknown fields. Send the writer's minor with each value and reject newer minors.

Termbase doesn't support:

- `char`, `bytes`, `record`, `f32`, `fixed32` and `fixed64`;
- optional and flattened fields, requirements and imported types;
- fields added in a later minor without a default or fill.

The Rust and C# implementations share the fixtures in [`tests/typecast/termbase`](../tests/typecast/termbase/).

## Streams of records

`typecast-stream` splits byte streams into records. An envelope defines the framing:

| Envelope          | Framing                                | Maximum record         |
| ----------------- | -------------------------------------- | ---------------------- |
| `LengthEnvelope`  | Prefix varint length header of up to 4 bytes | 256 MiB − 1 byte       |
| `NewlineEnvelope` | Newline after each record              | Platform integer limit |

`RecordStream` returns each complete record. It fails and resets on a malformed header or a record above its limit, 64 MiB by default. Duplex stream drivers use these envelopes.

`ChunkAssembler` joins the chunks of a record. A callback receives the first chunk and returns the size limit, or refuses the record. The remaining chunks of a refused or oversized record are discarded. .NET also accepts `ReadOnlySpan<byte>` chunks.

### Custom envelopes

When a record spans several reads, an envelope can skip the bytes it has already searched. Implement `resume_record` in Rust, `resumeRecord` in TypeScript or `IResumableEnvelope` in .NET. The size limit still applies to the entire record.

In TypeScript, an envelope with a length header and no footer can also implement `readRecordHeader`. `RecordStream` then copies further reads directly into the record's array. Large arrays are allocated after half of the record has arrived.

### Buffer reuse and quotas

- **TypeScript:** `process(bytes, receive, receiveReusable)` passes records assembled across reads to `receiveReusable`. Return `true` to let the stream overwrite the array, or `false` if any view of it is still in use. The stream keeps one array of up to 128 KiB and reuses it for a record of the same length. Other records go to `receive`.
- **.NET:** `Process` accepts an `IRecordQuota`, which reserves each record before allocation. If the quota refuses, `Process` returns `false` and keeps the remaining input for the next call. The stream releases the reservation if allocation or the receiver fails; otherwise the receiver must release it. Buffers above 256 KiB shrink after use.
