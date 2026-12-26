# Protocol definitions

A protocol folder contains a hand-written `model.protocol`, a schema folder a `model.schema`; each also contains the `.history` folder that records its versions (see [Versions](#versions)). A protocol model declares a duplex protocol, its messages and their types; a schema model declares types alone. Generators construct definitions only from root and imported `.history/*.data`, including the newest open record; they read raw model bytes only to verify the committed source hash, never to parse them. Generators use the newest minor of the selected major.

Protocols declare their types in the schema language of [schemas.md](schemas.md), which this page summarizes where protocols use it.

The multi-major [calculator conformance definition](../libs/duplex/fixtures/calculator/) records 1.0, 1.1 and 2.0 in its [`.history`](../libs/duplex/fixtures/calculator/.history/). It demonstrates both minor additions and a major layout change.

| Target     | Generation entry point                                                                                                                                                             |
| ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rust       | `typeport generate rs protocols/calculator --role client` writes `calculator_client.rs`                                                                                            |
| TypeScript | `typeport generate ts protocols/calculator --role client`; see the [TypeScript guide](../libs/duplex/ts/README.md#generated-modules)                                               |
| C#         | `typeport generate cs protocols/calculator --role client` (or `provider`), or `TypeportProtocol` items of `Typeport.Tools`; see the [.NET guide](../libs/duplex/dotnet/README.md#generated-code) |

[generation.md](generation.md) describes the command, `typeport.toml` and the packages.

## Syntax

For local VS Code highlighting of `model.protocol` and `model.schema`, install the repository's [developer extension](../apps/vscode/README.md#install).

```text
use core 1.0;
deprecated "2.0 reads keys";          // or `unsupported;`

protocol Io = "example-io" {
    open Credentials;                 // client handshake payload
    ack Session;                      // provider acceptance payload
    refuse Denial;                    // provider denial payload

    flavour stdio { health_check = off; }
    security authenticated;

    provider Page {                   // listens and handles these messages
        message OutputBatch { entries: list<Output> }
        message ReadKey { prompt: string } -> Result<Key, ReadFailure>
        message Count { to: u32 } -> Stream(Phase, u64)<u32>
        message Upload { name: string, chunks: Stream(_, Digest)<Chunk> } -> Receipt
    }
    client Program {}
}

const MAX_ROWS: u16 = 24;
struct PrintOptions { new_line: bool = true, replace: bool }
union Output { Print { text: string, flatten options: PrintOptions }, Clear }
union Key { Char(char), Enter, F(u8) }
enum Signal { Hang = 1, Kill = 9 }
```

Documentation comments are copied into generated code. Types, variants, members, messages, and peers use PascalCase. Fields use snake_case and become camelCase in TypeScript.

### Types and fields

- Primitive and collection types: `bool`, `char`, `string`, `bytes`, `u8`–`u64`, `i8`–`i64`, `f32`, `f64`, `fixed32`, `fixed64`, `list<T>`, and `record<K, V>`, whose keys `K` are `string`, with its requirements, or an enumeration. `record<V>` is `record<string, V>`. Keys are encoded as their type is: strings as text, enumeration members as their values.
- `T?` is nullable. `name?: T` is an optional field, distinct from null. `flatten name: Struct` embeds the struct's fields in its holder.
- `struct B extends A { ... }` declares the fields of `A` first, then its own, in one layout. Generated Rust structs have every field; TypeScript and C# classes extend the class of `A`. A struct extends one struct and can't change which in a minor version.
- `fixed32` and `fixed64` are unsigned fixed-width integers. TypeScript uses `bigint` for all 64-bit integers and `Uint8Array` for bytes.
- [String encodings](schemas.md#string-encodings) apply to message fields, handshake payloads, responses and stream items. For example, `message Read { path: string } -> Stream<string<utf16le>>` uses UTF-8 for the path and UTF-16LE for each response item. Message limits count wire bytes; string requirements count UTF-8 bytes.
- Enum members have explicit unique values below 2³² or implicit sequential values.
- `const NAME: T = value;` declares a scalar or enum constant. Constants cannot reference other constants.
- `name: T = value` supplies a default for older peers and generated constructors. Defaults may be literals, enum members, constants, null, lists of them such as `["src", "gs"]`, and records of them such as `{ "name": 1 }` or `{ Warning: 1 }` for enumeration keys; bytes and unions only allow null; a struct also allows `{}` when each of its fields is optional or has a default. A defaulted field is neither optional nor flattened.

### Requirements and limits

Types may declare requirements in parentheses:

```text
string(1..=32, match "[a-z0-9_]+")
bytes(..=256KiB)
u8(13..=120)
f64(0.0..=1.0)
list<string(..=16)>(..=8)
record<T>(1..)
```

Ranges are `min..=max`, `..=max`, or `min..`. Lengths count UTF-8 bytes, items, or entries. Requirements apply to present, non-null values and may nest. Patterns match the entire string in linear time; their compiled tables are limited to 256 KiB.

`limit 64KiB;` sets the maximum encoded size of each client-sent frame of a message. Set it on the protocol or an individual message; a message limit overrides the protocol limit. If neither declares one, the definition limit is **64 KiB**.

Core `max_message` is a separate limit, specified in [Sending and limits](../libs/duplex/SPEC.md#sending-and-limits).

`Stream<T>(..=1000)` bounds stream item count. Requirements, limits, timeouts, and flavours affect behavior rather than binary layout.

Providers validate client traffic before reading unbounded values and reject violations as `Invalid`. Senders validate unless configured with `skip_validation`; clients do not validate provider traffic except for `max_message`.

### Messages, streams, and handshakes

- A message without `->` is a notification. `-> T` returns one value; `-> Result<T, F>` also allows a declared failure of enum or union type `F`.
- `Stream(Start, End)<Item>` has a start, items, and an end. `_` omits the start or end; `Stream<Item>` omits both. Responses may also be `Result<Stream(...)<...>, F>`.
- A message's final field may be a stream. Its other fields form that stream's start.
- `-> T timeout 5s` sets the handler timeout, or the maximum delay between stream items. Response-credit waits do not count.
- `open`, `ack`, and `refuse` declare handshake payloads. Their acceptance and denial behavior is part of [negotiation](../libs/duplex/SPEC.md#negotiation).
- Message type ids are assigned per receiver in declaration order, then stored explicitly in each message entry. Client role is 0; provider role is 1. Field order, variant indices and resolved enum member values are likewise explicit in codec-neutral entries rather than derived from generator-side positions.

Stream credit, cancellation, timeout, validation, and failure behavior are defined in [Messages and streams](../libs/duplex/SPEC.md#messages-and-streams). Rust stream writers use `send_all` to write as credit permits. TypeScript stream APIs, including `sendAll`, are documented in the [TypeScript guide](../libs/duplex/ts/README.md#channels-and-streams). C# typed exchanges, stream handles (`IDownload`, `IUpload`, `IDuplexCall`), cancellation, and error reasons are documented in the [.NET guide](../libs/duplex/dotnet/README.md#typed-exchanges-streams-cancellation-and-reasons).

### Snapshot notifications

```text
message Position { entity_id: u32, x: f32, y: f32 } snapshot by entity_id
```

Use `snapshot by` for independent values where the receiver can skip intermediate
updates. It names one required `u32` field with no default. Only notifications can
declare a key. The generated accessor reads the field from the message.

The sender [registers a policy and binds the notification](../libs/duplex/README.md#delivery)
on a connected channel. Only an explicit offer can replace a pending value. An ordinary
send remains ordered. An offer for the same key retains the previous value's position
in the delivery order. Invalidate the key before sending a dependent event.

The field index is part of the protocol fingerprint. Adding, removing or changing the
key on an existing message requires a new major. A minor can append a new snapshot
notification. Binding fails if the negotiated minor predates that notification or
the connection uses a migration. Timing and storage limits are local settings.

### Imports

`use name;` declares the types, constants, and tags of the newest version of the schema folder `name` (its `model.schema` and `.history`, versioned like a protocol folder; a snake_case name reads its kebab-case folder, `use source_map;` reads `source-map/`) as if the file declared them; `use name M;` takes the newest minor of major `M`, and `use name M.m;` version `M.m`. Committing a version records the version of each import it uses. `use name as alias;` declares them as `alias.Name` instead, such as `alias.Settings` or `alias.MAX`; the alias is snake_case. A name that is declared twice is an error, unless both declarations come from the same schema version, as when two imports import it. Folders are found in the roots of the schema library the definition is loaded with, in the first root whose folder has a `model.schema`, so a protocol folder of the same name is skipped.

The generators declare only the items a schema declares itself; the code generated for an importing schema references the imported types and constants where the code of their own schema declares them, with that schema's codecs. `typeport generate` reads the imports of a folder from the folders next to it, or from the target's `roots`. Rust generators refer to the module of each imported schema by the `modules` option, `super::{snake}` by default (`super::limits::Limits` in the module of a schema importing `limits`). TypeScript generators take the module of each schema (`TsImportTable`, `import { Limits } from ...`, or `import * as l from ...` for an alias) and C# generators its namespace (`CsNamespaceTable`, `using ...;`, or `using L = ...;` with `L.Limits` for an alias). Protocols import schemas the same way, and `roots = ["schemas"]` reads the imports from those folders instead of the one next to their own, as a protocol folder `protocols/doctor` does to import the schema folder `schemas/doctor` (record it with `typeport commit protocols/doctor --root schemas --root duplex`); duplex-ts's `Module::with_imports` takes a `TsImportTable` and exports the imported names again for the modules that import the generated one, and duplex-cs's `Module::with_imports` takes a `CsNamespaceTable`. A migration requires both majors to import an imported schema at one major, as it references the schema's types in one module. The [`measure` conformance protocol](../libs/duplex/fixtures/measure/) imports [`units`](../libs/duplex/fixtures/units/) in all three languages.

A minor may import a newer minor of the same schema major; another major or an older minor requires a new major. An imported type has the layout of its schema: its fields, variants, and members count from the minors of that schema, and the generated code writes and reads it at the minor of the schema that the writer's or reader's minor imports. `gauge 1.0` importing `ruler 1.1` writes `Ruler` at ruler's minor 1 even at gauge's minor 0. Moving a type into a schema therefore changes no fingerprint only when the schema adds its fields, variants, and members in the same minors as the definition did. Only message fields and the fields of declared types switch to the imported minor: a handshake payload, response, failure, or stream value of a schema imported at other minors than the protocol's would be written at the protocol's minor, so generation rejects it; make it a field of a struct the protocol declares.

### Tags

A tag is metadata on a definition item. Generators expose tags as metadata for conversion and routing. Declare every tag with its value type, or with no value for a flag, and the places where it may appear:

```text
/// A message's id elsewhere.
tag game_id: u32 on message;
tag list: string on field;
tag window on field;                          // a flag
tag alias: string on field, variant repeated; // more than once on one item
tag kind: Kind on struct, enum;               // a member of an enumeration
tag range: Range on field;                    // a struct, given field by field

struct Range { min: i32, max: i32 = 100 }

@game_id(34)
message Scan { @list("strValues") ip: string, @list("intValues") @window pid: i32 }
message Volume { @range(min = -20, max = 20) balance: i32, @range(min = 0) level: i32 }
```

- Places are `protocol`, `message`, `field` (of a message, struct or variant), `struct`, `union`, `variant`, `enum`, and `member`. A stream takes no tags.
- A value is a literal or constant of the tag's type: a boolean, character, text, number, or member of an enumeration.
- A tag's type may also be a struct whose fields take such values. Its value names the fields, `@range(min = -20, max = 20)`, or is the same map in braces, `@range({ min: 0 })`; a field it doesn't name takes its default. An unknown field, a field given twice, a missing field without a default, and a value of the wrong type are errors at the tag. The history records the value as the map of its field names. A field's default of a struct type remains `{}`, the defaults of its fields.
- An item takes any number of tags in the order written. A tag occurs once per item unless declared `repeated`.
- Ordinary `tag` declarations and values are not part of the layout, fingerprint, or migrations. They may change in any minor, released or not. `const tag` declarations and values are versioned (see [Versions](#versions)).

Generated code retains tags as data. See the [TypeScript tag API](../libs/duplex/ts/README.md#tags) and [C# tag API](../libs/duplex/dotnet/README.md#tags). Rust exposes them through `typedef_core` as follows:

| Definition item                           | Rust metadata                                                          |
| ----------------------------------------- | ---------------------------------------------------------------------- |
| Protocol, message, struct, union, or enum | `Metadata::TAGS`                                                       |
| Fields of a message, struct, or variant   | `Metadata::FIELDS`, and by name `FieldAccess::find_field` → `ValueRef` |
| Variant or enum member                    | `ValueRef::Variant` / `Member`                                         |

A struct-typed tag's value is `TagValue::Fields`, each field in declaration order, and `Tag::field(name)` reads one. In C# it is a `Dictionary<string, object?>` of the field names and values, and in TypeScript an object of them.

Rust also generates an enum of handled notifications (`{Peer}Notification`) for each receiving peer. Call
`{Peer}Notification::attach(&mut builder, handler)` before connecting or listening. The handler receives one value
with its `name`, `tags`, and fields. The generated `{Peer}Channel` trait has a `send_{message}` method per message
the peer sends. The peer's `ClientChannel` or `ProviderChannel` implements it for any driver, so sending code can store a
`dyn {Peer}Channel` without naming the driver type. `WeakChannel::upgrade()` returns the shared `Channel`; convert it with
`ClientChannel::from` or `ProviderChannel::from` to use the trait.

### Flavours and security

`flavour transport { ... }` overrides channel behavior for a named driver transport:

```text
health_check = off;
health_check = { interval = 1s, unhealthy_threshold = 2, close_threshold = 5 };
stream_window = 64;
timeout = 30s;
max_message = 4MiB;
```

Channel options take precedence over flavours, then driver and core defaults. Durations use milliseconds or `ms`, `s`, `m`; sizes use bytes or `B`, `KiB`, `MiB`, `GiB`. Health-check defaults and their algorithm are defined in [Health checks](../libs/duplex/SPEC.md#health-checks).

`security encrypted;` or `security authenticated;` declares the required transport security. Append `signed` to require signed batches. Incompatible channels close as `Insecure`; see [Security](../libs/duplex/SPEC.md#security).

## Versions

A protocol folder records its versions like a schema folder: [history.md](history.md) describes the `.history` folder,
the `typeport` commands, the commit questions and the rules for types. A protocol adds its own rules:

| A minor may                                                                                                            | Only a major may                                                |
| ---------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| Append messages to either peer block                                                                                   | Remove or move messages; change responses, failures, or streams |
| Rename messages; change the protocol's name, limit, security and flavours, peer names, and message timeouts and limits | Change the channel, the core major, or handshake payloads       |

The `[rename]` question of a new major also covers removed messages.

`deprecated 1.0 "note";` and `unsupported 1.0;` in the model declare the status of a version. Commit stores every version's status, including implicit current ones, in the newest major's footer; changing a status refreshes only that footer.

Peers use the client's major and the older minor. Fields introduced later are absent or defaulted; newer messages, variants, and members fail as `UnsupportedVersion`. Negotiation and migration behavior are specified in [Versions and connections](../libs/duplex/SPEC.md#versions-and-connections).

## Migrations

Providers chain migrations between consecutive majors to upgrade incoming traffic and downgrade outgoing traffic. In Rust, a target with `migrations = true` writes the calculator's two majors and the migration between them:

```toml
[[target]]
language = "rs"
folders = ["protocols/calculator"]
output = "src/generated"
role = "provider"
migrations = true
```

```rust
mod generated {
    pub mod calculator_provider; // 2.x
    pub mod calculator_v1_provider; // 1.x
    pub mod calculator_v1_provider_migration; // the conversions from 1.x to 2.x
}
```

Generated migrations pair messages by name or rename and receiver, and typedef pairs their fields and the fields, variants and members of their types the same way. A message or segment converts automatically when everything in it pairs up: paired fields agree on being optional and flattened, fields only the target has are optional, defaulted or filled, fields only the source has are optional, defaulted or dropped, and declared types convert through one method per type, such as `up_daemon` or `downPhase`. That method has a body when every field, variant and member of the type pairs up or has a rule, fails when the migration marks the type unavailable, and is written by hand otherwise; a hand-written conversion fails with typedef-core's `MigrationError`, which duplex reports as `UnsupportedVersion`. Messages present in only one major fail as `UnsupportedVersion`. Handshake payloads cannot change across migrated majors.

Register each consecutive migration step on `duplex_provider::Provider` with `migration.attach(&mut provider)` before calling `provider.listen()?`. Steps may be registered in any order; `listen()` validates that the chain ends at the listener's peer.

TypeScript migration generation and channel registration are described in the [TypeScript guide](../libs/duplex/ts/README.md#migrations).

## Binary layout and shared contract

- Fields are grouped by their introducing minor. Each block starts with flags for booleans and optional/nullable presence, followed by present values in declaration order.
- Integers use varuints, zigzagged when signed; `u8` and `i8` use one byte. Fixed-width integers and floats are little-endian. Strings, bytes, lists, and records are length-prefixed.
- Unions encode a variant index followed by its payload; enums encode the member value.
- Batch and frame layouts belong to the [core definition](../libs/duplex/core/).

`duplex_protocol::Plan` is the shared layout contract for every generator. It resolves field blocks, flags, encodings, additions, fingerprints, and message ownership. `MigrationPlan` resolves shared message segments and automatic rewrites on top of typedef's `TypeMigration`; `Symbol` supplies generated names.

Rust, TypeScript, and C# conformance tests read and write every fixture in [`libs/duplex/fixtures/binary.json`](../libs/duplex/fixtures/binary.json).

## Runtime and drivers

Core layouts, behavior, and executable scenarios live in [`libs/duplex/`](../libs/duplex/). See [`libs/duplex/SPEC.md`](../libs/duplex/SPEC.md) for hubs, transports, batching, security, connections, streams, limits, and backpressure.

The Rust, TypeScript and .NET hubs check the [incoming processing budget](../libs/duplex/SPEC.md#incoming-processing)
between handlers. When a handler exhausts the 1 ms budget, the hub yields before starting the
next queued handler. A single synchronous decode or handler can still take longer than 1 ms
and delay other connections on the same thread.

| Transport                       | Rust                                                                                           | TypeScript                                             | .NET                                                                          |
| ------------------------------- | ---------------------------------------------------------------------------------------------- | ------------------------------------------------------ | ----------------------------------------------------------------------------- |
| Worker                          | `duplex-{client,provider}-driver-worker`: `worker` in WebAssembly, `port` between native tasks | `@typeport/duplex-{client,provider}-driver-worker`     | `Typeport.Duplex.{Client,Provider}.Driver.Worker`: `WorkerPort` between hubs  |
| Byte stream                     | `duplex-{client,provider}-driver-stream`                                                       | `@typeport/duplex-{client,provider}-driver-stream`     | `Typeport.Duplex.{Client,Provider}.Driver.Stream`                             |
| Child-process worker            | `duplex-{client,provider}-driver-worker`: `host` and `child`                                   | `/process` of the worker drivers                       | `PrepareProcess` and `PrepareStandardIO` of the worker drivers, on `net10.0`  |
| HTTP                            | `duplex-{client,provider}-driver-http`                                                         | `@typeport/duplex-{client,provider}-driver-http`       | `Typeport.Duplex.{Client,Provider}.Driver.Http`                               |
| WebSocket                       | `duplex-{client,provider}-driver-websocket`                                                    | `@typeport/duplex-{client,provider}-driver-websocket`  | `Typeport.Duplex.{Client,Provider}.Driver.WebSocket`                          |
| Memory, for peers on one thread | `duplex-{client,provider}-driver-worker`: `local`                                              | `LocalWorker` of the worker drivers                    | `WorkerPort` between two hubs that the thread pumps                           |
| Tests                           | `duplex-test-support::Memory`                                                                  | Package test drivers                                   | `Typeport.Duplex.TestSupport` (`MemoryDriver`, `QueuingDriver`)               |

Rust separates `duplex-client` (`Client`, `ClientChannel`) and `duplex-provider` (`Provider`, `ProviderChannel`) over shared `duplex-channel` (`Channel`), `duplex-transport` (`Transport`, `Driver`) and `duplex-core` (protocol descriptors). TypeScript has the same division under `@typeport/`, and .NET under `Typeport.Duplex.`: `Client` (`ClientChannel`) and `Provider` (`ProviderChannel`) over `Channel` (`DuplexChannel`), `Transport` (`Transport`, `Hub`, `IDriver`) and `Core` (protocol descriptors). Rust drivers enable no feature by default; the [driver features](../libs/duplex/README.md#driver-features) list what a program enables, such as `stdio` of `duplex-provider-driver-stream` for a provider on standard input and output.

Drivers advertise `CLIENT`, `PROVIDER`, and `PERSISTENT` capabilities. Channels require a compatible driver. The client drivers grant `CLIENT` and the provider drivers `PROVIDER`; .NET declares them as `DriverRoles`. One transport can combine both: stream, WebSocket and worker transports [in Rust](../libs/duplex/README.md#startup-order), stream and worker transports [in TypeScript](../libs/duplex/ts/README.md#using-both-roles-on-one-transport), and stream, WebSocket and worker transports [in .NET](../libs/duplex/dotnet/README.md#both-roles-on-one-transport). Protocols whose clients receive unsolicited messages require `PERSISTENT`. Driver packages document transport-specific setup and limits; the packages are indexed in the [TypeScript](../libs/duplex/ts/README.md#packages) and [.NET](../libs/duplex/dotnet/README.md#packages) guides.

### Borrowing request data in Rust

`Channel::handle` and generated routers receive owned requests. For an incoming request with fields
that can borrow from the frame, the Rust generator also supplies a view such as `ConfirmRef<'a>`.
Register `handle_ref` on the `Client` or `Provider` builder (or on the attached `Channel`) to use it:

```rust
user.handle_ref::<Confirm>(|message, response, next| {
    if message.question.ends_with('?') {
        response.respond(true);
    } else {
        next.call(message.into_owned(), response);
    }
})?;
```

Here `message.question` is an `&str` valid for the duration of the callback. A handler can retain
the responder independently. Call `into_owned()` to retain the request or forward it to a regular
handler. Register the borrowed handler first, before attaching a router for that request.
`handle_ref` returns `HandlerAlreadyRegistered` if the request already has a handler. Both forms
use the negotiated minor, input validation settings and the same rejection rules.
