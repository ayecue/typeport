# Protocol definitions

A protocol folder contains a `model.protocol`, which you edit, and a `.history` folder with its recorded versions ([history.md](history.md)). A protocol declares a client, a provider, their messages and the message types. Types use the [schema language](schemas.md).

Generate bindings for each role with [`typeport generate`](generation.md):

```sh
typeport generate ts protocols/calculator --role client
```

The [TypeScript](../libs/duplex/ts/README.md#generated-modules) and [.NET](../libs/duplex/dotnet/README.md#generated-code) guides describe the generated code. The [Duplex README](../libs/duplex/README.md) covers Rust, and [SPEC.md](../libs/duplex/SPEC.md) defines the runtime behavior. The [VS Code extension](../apps/vscode/README.md#install) highlights definitions.

## Syntax

```text
use core 2.0;

protocol Io = "example-io" {
    open Credentials;
    ack Session;
    refuse Denial;

    limit 32KiB;
    security authenticated;
    flavour stdio { health_check = off; }

    provider Page {
        message OutputBatch { entries: list<Output> } limit 256KiB
        message ReadKey { prompt: string } -> Result<Key, ReadFailure> timeout 5s
        message Count { to: u32 } -> Stream(Phase, u64)<u32>(..=1000)
        message Upload { name: string, chunks: Stream(_, Digest)<Chunk> } -> Receipt
    }
    client Program {
        message Position { entity_id: u32, x: f32, y: f32 } snapshot by entity_id
    }
}

struct Credentials { token: string(..=256) }
struct Session { id: u64 }
enum Denial { BadToken, Full }
struct PrintOptions { new_line: bool = true, replace: bool }
union Output { Print { text: string, flatten options: PrintOptions }, Clear }
union Key { Char(char), Enter, F(u8) }
enum ReadFailure { Closed }
enum Phase { Started }
struct Chunk { data: bytes(..=16KiB) }
struct Digest { sha: bytes(32..=32) }
struct Receipt { size: u64 }
```

- `use core 2.0;` is required. `use` lines come first, then version statuses, then other items.
- A model contains one protocol with one client and one provider. The string names the channel.
- Each peer block lists the messages that peer receives.
- `Result` and `Stream` are reserved names.

### Messages, streams, and handshakes

| Syntax                     | Meaning                                                          |
| -------------------------- | ---------------------------------------------------------------- |
| `message M { ... }`        | Notification                                                     |
| `-> T`                     | Response with one value                                          |
| `-> Result<T, F>`          | Response or failure; `F` is a declared enumeration or union      |
| `-> Stream<T>`             | Stream of items                                                  |
| `-> Stream(Start, End)<T>` | Stream with a start and an end value; `_` omits either           |
| `field: Stream<T>`         | Stream sent with the message                                     |
| `timeout 5s`               | Maximum time for the handler to respond, or between stream items |
| `limit 256KiB`             | See [Requirements and limits](#requirements-and-limits)          |

A streaming field must be the last field of a message with a response. It can have an end value but no start value, and can't be optional, flattened or tagged. `Result` also accepts a stream: `Result<Stream<T>, F>`. Waiting for response credit doesn't count toward the timeout.

`open` is the client's handshake payload, `ack` the provider's acceptance and `refuse` its refusal, a declared enumeration or union. All three are optional. See [Negotiation](../libs/duplex/SPEC.md#negotiation) and [Messages and streams](../libs/duplex/SPEC.md#messages-and-streams).

### Requirements and limits

Protocol types accept the [requirements](schemas.md#requirements) of schemas. `Stream<T>(..=1000)` limits the number of items.

`limit` sets the maximum encoded size of each frame a client sends for a message. A message limit overrides the protocol limit; the default is **64 KiB**. `commit` rejects messages whose declared maximum size exceeds the limit. Provider notifications can't declare one. Limits count encoded bytes, while string requirements count UTF-8 bytes.

`max_message` is a separate [transport limit](../libs/duplex/SPEC.md#sending-and-limits) for both directions.

Providers check requirements and limits on receipt and reject violations as `Invalid`. Senders check requirements unless `skip_validation` is set. Clients check only `max_message` on receipt.

### Snapshot notifications

```text
message Position { entity_id: u32, x: f32, y: f32 } snapshot by entity_id
```

`snapshot by` lets a pending notification be replaced by a newer one with the same key. Use it for values where the receiver can skip intermediate updates. The key must be a required `u32` field without a default, and the message must be a notification.

[Bind the notification](../libs/duplex/README.md#delivery) on a connected channel, then submit values. A submitted value replaces the pending value of its key and keeps its position in the queue. Ordinary sends deliver every value. Invalidate the key before sending an event that depends on it.

Adding, removing or changing the key of an existing message requires a new major. Binding fails if the negotiated minor doesn't contain the message or the connection uses a migration.

### Imports

Protocols [import schemas](schemas.md#imports) with `use name;`. If the schemas are in another folder, pass it to the command or set `roots` in [`typeport.toml`](generation.md#typeporttoml):

```sh
typeport commit protocols/doctor --root schemas
```

If the imported minor differs from the protocol's minor, handshake payloads, responses, failures and stream values can't use the imported type directly. Wrap it in a struct declared by the protocol. The [`measure`](../tests/duplex/fixtures/measure/) protocol, which imports [`units`](../tests/duplex/fixtures/units/), is a complete example.

### Tags

Protocols accept the [tags](schemas.md#tags) of schemas and add the places `protocol` and `message`:

```text
tag game_id: u32 on message;
tag list: string on field;

@game_id(34)
message Scan { @list("strValues") ip: string, pid: i32 }
```

See the [TypeScript](../libs/duplex/ts/README.md#tags) and [C#](../libs/duplex/dotnet/README.md#tags) APIs. In Rust, `typedef_core` provides:

| Item                                          | Metadata                                                           |
| --------------------------------------------- | ------------------------------------------------------------------ |
| Protocol, message, struct, union, enumeration | `Metadata::TAGS`                                                   |
| Field                                         | `Metadata::FIELDS`; `FieldAccess::find_field` returns a `ValueRef` |
| Variant, member                               | `ValueRef::Variant`, `ValueRef::Member`                            |

A struct tag is a `TagValue::Fields` in Rust, an object in TypeScript and a `Dictionary<string, object?>` in C#.

### Flavours and security

A flavour sets channel defaults for one transport:

```text
flavour tcp {
    health_check = { interval = 1s, unhealthy_threshold = 2, close_threshold = 5 };
    stream_window = 64;
    timeout = 30s;
    max_message = 4MiB;
}
```

All settings are optional; `health_check = off;` disables [health checks](../libs/duplex/SPEC.md#health-checks). Durations accept `ms` (default), `s` and `m`. Channel options override flavours, which override driver and core defaults.

`security encrypted;` and `security authenticated;` set the minimum transport [security](../libs/duplex/SPEC.md#security). Append `signed` to require signed batches. Channels on other transports close as `Insecure`.

## Versions

The [rules for schemas](history.md#minors-and-majors) apply to protocols, with these additions:

| Minor                                                                        | Major                                                    |
| ---------------------------------------------------------------------------- | -------------------------------------------------------- |
| Append messages                                                              | Remove, rename, reorder or move messages                 |
| Append optional or defaulted message fields                                  | Change responses, failures, streams or snapshot keys     |
| Change the protocol name, peer names, limits, timeouts, security or flavours | Change the channel, the core major or handshake payloads |

Handshake payload types can't gain fields, variants or members in a minor.

Declare the status of a version after the `use` lines, then commit:

```text
deprecated 1.0 "1.1 reports the duration";
unsupported 1.1;
```

Peers communicate at the client's major and the older of their minors. Messages, variants and members added later fail as `UnsupportedVersion`. See [Versions and connections](../libs/duplex/SPEC.md#versions-and-connections).

## Migrations

A provider can serve clients of older majors by converting their messages. Enable `migrations` in a Rust, TypeScript or C# target (`true` / `"automatic"`, `"manual"`, or `"types"`):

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
    pub mod calculator_v1_provider_migration; // conversions between 1.x and 2.x
}
```

Automatic migrations convert messages, fields, variants, members and handshake payloads (`open`, `ack`, `refuse`) that match by name or have a rename or rule in the [commit responses](history.md#questions), including numeric widening/narrowing, optional/nullable changes, union payload evolution and local `flatten` alignment. Implement any remaining type-level or field-level hook methods, such as `up_daemon` (Rust), `downPhase` (TypeScript) or `UpDaemon` (C#). Return a migration error if a value can't be converted; the request fails as `UnsupportedVersion`. So do unmapped messages that exist in only one major.

You can also customize protocol migrations at runtime across Rust, TypeScript and C#:

- **Direct multi-major jumps**: Register a step directly from `v1` to `v3` (generated via `migration_pairs = [[1, 3]]` or built by hand) instead of chaining every intermediate major. The runtime validates that steps form an acyclic graph reaching the provider's major.
- **Handshake payload migration**: Override `migrate_open` / `migrate_ack` / `migrate_refusal` (`migrateOpen` / `migrateAck` / `migrateRefusal` in TypeScript; `MigrateOpen` / `MigrateAck` / `MigrateRefusal` in C#) when handshake payloads change across majors.
- **Per-connection state**: Register a factory (`Provider::migrate_per_connection` in Rust, `Migration.perConnection` in TypeScript, `Migration.CreatePerConnection` in C#) that receives a `MigrationContext` with the negotiated versions and creates a stateful migration instance per connection.
- **Legacy message interception**: Intercept messages that no longer exist in the current major (returning `InterceptOutcome` in Rust or `InterceptResult` in TypeScript and C#) to reply directly, fail, stream, or reject without routing to the current provider.
- **Standalone custom migrations**: Use `migrations = "types"` (which generates older major types without adapter scaffolding) together with `MigrationBuilder` to compose hand-written migrations directly in code.

Both majors must import the same major of a shared schema.

In Rust, attach each step to the `Provider` with `migration.attach(&mut provider)` or `provider.migrate_per_connection(...)` before `listen()`. TypeScript channels accept [`migrations`](../libs/duplex/ts/README.md#migrations) in their options, and .NET channels accept [`Migrations`](../libs/duplex/dotnet/README.md#migrations) on `ProviderOptions`. Steps can be supplied in any order; listening verifies that every path reaches the provider's major without cycles.

The [`calculator`](../tests/duplex/fixtures/calculator/) fixture contains 1.0, 1.1 and 2.0.

## Rust bindings

[Startup order](../libs/duplex/README.md#startup-order) shows how to create and connect channels.

- `{Peer}Notification` is an enum of the notifications a peer receives. Register a handler with `{Peer}Notification::attach(&mut builder, handler)` before connecting or listening.
- `{Peer}Channel` is a trait with a `send_{message}` method for each message the peer sends. Use `dyn {Peer}Channel` to store a channel without its driver type.

### Borrowing request data in Rust

`handle_ref` receives requests that borrow strings and bytes from the received frame:

```rust
user.handle_ref::<Confirm>(|message, response, next| {
    if message.question.ends_with('?') {
        response.respond(true);
    } else {
        next.call(message.into_owned(), response);
    }
})?;
```

The view, here `ConfirmRef<'a>`, is valid during the callback. Call `into_owned()` to keep it or pass it on. Register `handle_ref` before the router of the same request; otherwise it returns `HandlerAlreadyRegistered`.

## Transports

Each driver package supports one role. Replace `{role}` with `client` or `provider`; .NET packages use `Client` or `Provider`.

| Transport                   | Rust                             | TypeScript                                 | .NET                                      |
| --------------------------- | -------------------------------- | ------------------------------------------ | ----------------------------------------- |
| TCP and byte streams        | `duplex-{role}-driver-stream`    | `@typeport/duplex-{role}-driver-stream`    | `Typeport.Duplex.{Role}.Driver.Stream`    |
| HTTP                        | `duplex-{role}-driver-http`      | `@typeport/duplex-{role}-driver-http`      | `Typeport.Duplex.{Role}.Driver.Http`      |
| WebSocket                   | `duplex-{role}-driver-websocket` | `@typeport/duplex-{role}-driver-websocket` | `Typeport.Duplex.{Role}.Driver.WebSocket` |
| Workers and child processes | `duplex-{role}-driver-worker`    | `@typeport/duplex-{role}-driver-worker`    | `Typeport.Duplex.{Role}.Driver.Worker`    |

All of these drivers carry messages in both directions. A custom driver needs the `PERSISTENT` capability for protocols whose client receives notifications or requests. Stream and worker transports can carry both roles on one connection, as can WebSocket in Rust and .NET. See [Rust driver features](../libs/duplex/README.md#driver-features), [TypeScript packages](../libs/duplex/ts/README.md#packages) and [.NET packages](../libs/duplex/dotnet/README.md#packages).
