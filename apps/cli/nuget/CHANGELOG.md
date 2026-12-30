# Typeport.Tools

## 1.0.1 · 2026-12-30

### Patch changes

- duplex-channel, duplex-client, duplex-transport, @typeport/duplex-channel, @typeport/duplex-client, @typeport/duplex-transport, Typeport.Duplex.Channel, Typeport.Duplex.Client, Typeport.Duplex.Transport: Report `VersionMismatch` when a client and provider run different Duplex core majors, such as 0.6 and 1.0, instead of retrying until `Timeout`. Providers refuse core 1 clients, and clients close when a provider of another core major listens. Secure transports report `VersionMismatch` instead of `Insecure`. The client's version refusal identifies the peer to update.
- typeport-cli, duplex-cs, duplex-protocol, duplex-ts, typeport-generator-core, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary-layout-cs, typecast-json-cs, typedef-cs, typedef-rs, typedef-schema, typedef-ts: Fix generated protocol migrations that move fields into or out of a flattened struct. Rust migrations with text or lists didn't compile, and TypeScript and C# migrations left out the flattened fields. Rust migrations no longer trigger the Clippy lints `needless_question_mark`, `redundant_field_names` and `ptr_arg`.

  A `manual field` rule on a flattened struct now works in every language. Rust migrations ignored the result of the method you implement, and TypeScript and C# migrations had no method. If your schema has such a rule, its TypeScript or C# migration has a new abstract method to implement.

  C# migrations that convert several optional or nullable fields of one message, struct or variant now compile.

  C# code for a field filled with `map` from a `bool` now compiles, in migrations and in the JSON and binary codecs.

  `typeport generate` now reports a protocol version of encoding revision 0 as an error instead of panicking.

## 1.0.0 · 2026-12-29

### Minor changes

- Typeport 1.0 uses Duplex core 2.0. Upgrade both peers and regenerate their bindings. `MessageItems` and `ResponseItems` can carry several stream items for one exchange. Each item consumes one credit.

- Generate C# bindings in the `.Client` and `.Provider` namespaces. Generated code checks `GeneratedCode_1_0Attribute` and the matching role attribute. Providers use `HandleHandshake` for asynchronous decisions and `HealthCheck.ApplyOverrides` for protocol settings.

- Use the same version and package variant throughout. MSBuild reports `TPD001` for a version mismatch and `TPD002` for mixing source and assembly variants of the same library.

- MSBuild detects duplicate output paths. The tools package contains the CLI and build targets. Reference the runtime packages separately.

- Binary codecs use encoding revision 1. For a locked revision 0 schema, run `typeport commit <folder>` and answer the migration questions to create a new major. Keep the revision 0 decoder for stored data.

- Generated C# preserves the declared types of `u8`, `i8`, `u16` and `i16` literals. JSON readers now compile when these fields have defaults. Tag values box as `byte`, `sbyte`, `ushort` and `short`, respectively.

- MSBuild applies `Migrations` per schema or protocol. A project can mix items that omit `Migrations` with items that specify a migration mode.

## 0.6.1 · 2026-12-23

### Patch changes

- reman-typeport, reman-es-typeport: The `reman-typeport` worker uses reman 1.3 and typeport 0.6. It keeps working with reman 1.2.

## 0.6.0 · 2026-12-23

### Patch changes

- typeport-generator-rs, typecast-binary, typecast-core, @typeport/duplex-core, @typeport/typecast-binary: Rust binary writers use `Encode::encode_items` to write lists of bytes, booleans and floating-point values in bulk. The default method encodes each item in order. Rust generation formats modules without cloning their syntax trees.

  TypeScript Duplex writes the last slice directly into an independently owned batch using `BinaryWriter.fromPrefix`. Outgoing requests allocate a delivery queue only when stream items need to wait.
- typecast-binary-layout-rs, typecast-core, typecast-json, typecast-json-rs, typecast-module-rs, typecast-stream, typecast-termbase-rs, typedef-core, typedef-rs, @typeport/typecast-binary, @typeport/typecast-core, @typeport/typecast-json, Typeport.Typecast.Json: JSON writers check enum record keys at the same minor as enum values. Regenerate Rust modules to pick up the key metadata and the fixes for fields that shadow decoder variables and enum members named `Err`. Rust's default JSON writer uses the newest minor.

  TypeScript preserves a leading U+FEFF in binary strings, avoids unnecessary UTF-8 copies, rejects out-of-range JSON floats and unpaired surrogates, and requires mandatory fields to be present on the decoded object. `ImportMinorMapping.resolve` now also accepts a mapping directly as a static method. Large newline-delimited records no longer grow byte by byte in Rust, and .NET handles the maximum configured length without overflow.
- Typeport.Duplex.Driver.Stream, Typeport.Typecast.Binary: `LengthEnvelope.WriteHeader` appends a length prefix to an existing binary writer. The Duplex stream driver reuses that writer across direct and queued writes, avoiding per-record header allocations.
- duplex-cs, Typeport.Duplex.Core, Typeport.Duplex.Driver.Stream, Typeport.Duplex.Security.Sources, Typeport.Duplex.Security: `Typeport.Duplex.Security` encrypts .NET transports with the same Noise handshake as Rust and TypeScript, with optional identities and signed batches. `Transport`, `StreamDriver` and `TcpProvider` take it as `security`. Protocols that declare `security` now connect on .NET once their provider is regenerated; their generated code requires `Typeport.Duplex.GeneratedCode_0_6`.
- Typeport.Duplex.Core, Typeport.Duplex.Driver.Stream: A .NET TCP client that stops reading no longer blocks the other connections of its hub. `StreamDriver` writes a batch of up to 2 KiB immediately when the socket polls as writable, and queues other batches for a writer thread per connection. Batches of up to 16 KiB share one write with their length header. `StreamDriver.Dispose` writes the batches already sent before it closes the stream, for at most 5 seconds.

  Channels fail new writes as `Overload` once 16 MiB await transmission, including the bytes a driver reports through the new `IQueuingDriver.QueuedBytes`. An `Overload` thrown by a send inside a router's method drops that message instead of ending the hub's thread.
- duplex-core, @typeport/duplex-core, Typeport.Duplex.Core: An incomplete notification no longer causes a scan of all waiting work for every new message. Fragments from other connections and repeated handshakes no longer interfere with reassembly. Oversized duplicate requests cannot reject the original pending request.

  In Rust and TypeScript, oversized final responses now release the pending request slot. TypeScript also drains deferred stream credit without repeatedly scanning removed grants.

  TypeScript and .NET discard queued notifications from an earlier session even when the connection id is reused. In .NET, an old request can no longer consume a new session's pending exchange id.
- duplex-core, @typeport/duplex-core: Secure transports encrypt with native code: Node uses `node:crypto` for ciphers, keys and signatures, and Rust uses `ring` for ChaCha20-Poly1305. Browsers and WebAssembly keep the previous implementations. The encrypted format is unchanged, so old and new peers connect. Building the Rust `security` feature now needs a C compiler, except for WebAssembly.
- duplex-core, @typeport/duplex-core, Typeport.Duplex.Core: Messages queued before a connection are no longer lost when 16 MiB already await transmission. A provider responds to an `Open` once its `Ack` can be written; before, it became active although the client never received the `Ack`. Queued messages stay in order until they can be written. Once connected, new messages fail as `Overload` until then.

  Stream credit, cancellations and rejections are no longer lost at this limit; they are written once there is capacity. Deferred credit is discarded with its stream. Before, a stream could stall, a canceled request could keep running, and a rejected request could remain without a response.

  In TypeScript, health checks, `close`, cancellations and reads from a stream no longer throw `Overload`.

  TypeScript no longer grants credit for items read after the end of their stream.
- duplex-core, duplex-rs, typecast-binary, typecast-binary-layout-rs, typecast-stream: Rust Duplex channels can borrow incoming request data with `handle_ref`. Register it before other handlers for that request and call `into_owned()` to retain or forward the request. Bindings with borrowed requests require the 0.6 Duplex runtime contract. Existing bindings and owned handlers continue to work. Binary readers use SIMD UTF-8 validation on supported targets, and fragmented records reserve space for the tail once at least half the record has arrived.
- duplex-core, @typeport/duplex-core, @typeport/duplex-driver-stream, @typeport/typecast-stream, Typeport.Duplex.Core: Rust and TypeScript Duplex check the 1 ms processing budget between handlers. Rust also transfers pending work to another scheduler if the connection due to run it is dropped.

  The .NET hub handles at most 1024 messages or 1 ms of messages per task, and alternates between its transports. Before, a transport handled every message of a batch before another transport could run. `Transport.Receive` can now return before all messages of its batch are handled; the remaining ones run as hub tasks, or are dropped if the transport disconnects first, as in Rust and TypeScript.

  The .NET hub alternates between tasks and due timers. Before, timers such as health checks waited until no task was left, which sustained traffic could delay indefinitely. An interval that is overdue by several periods now runs once instead of once per period.

  The Node stream driver can reuse storage for split batches of fragments. TypeScript receivers opt in with `receiveReusable`, and `RecordStream.process` accepts an optional callback for assembled records. Returning `true` releases the array for reuse.

  The TypeScript frame encoder calls the negotiated payload codec directly, avoiding a callback allocation for each message and stream item.
- duplex-core, @typeport/duplex-core, @typeport/duplex-driver-stream, @typeport/typecast-binary, @typeport/typecast-core, @typeport/typecast-stream: Small writes queued behind a large Duplex request no longer flush a fragment on every write. Rust and TypeScript preserve channel order and count all pending bytes toward the transport limit. The Node stream driver groups large socket batches with their length headers without copying the payload. TypeScript length-prefixed envelopes can expose `readRecordHeader` so the stream reader can assemble split records directly in the receiving array.
- @typeport/duplex-core, @typeport/duplex-driver-stream: The Node stream driver groups stream items, credit updates and response endings written by promise continuations in the same turn. Short batches use one buffer for the length and payload. The wire format and credit rules are unchanged.

  Custom TypeScript drivers can opt into this scheduling with `deferStreamFlush`. Existing drivers keep their current flush behavior.
- duplex-core, typecast-stream, @typeport/duplex-core: Duplex updates adaptive stream windows only when the largest observed item grows and stops replenishing credit when draining completed responses. Rust routes reassembled requests without copying the complete frame and avoids doubling the assembly buffer for a short final chunk.

  TypeScript `sendAll` finishes when the last item uses the remaining credit and excludes waits for response credit from the handler timeout. Channels sharing a batch now use integer fragment sizes in bytes even when the batch length is not evenly divisible among them.

  On Node.js, Duplex uses `Buffer.concat` for large contiguous payloads in the final slice. Drivers still receive an independently transferable `Uint8Array` for each batch.
- duplex-rs, typeport-generator-rs, typecast-binary-layout-rs, typecast-json-rs, typecast-termbase-rs, typedef-rs: Generated Rust passes `cargo clippy -- -D warnings -W clippy::pedantic` without allowances in the crate that includes it. Long numbers have digit separators (`4_294_967_295`, `100_000.25`), impls elide lifetimes they name once, conversions to owned values name `into_owned` instead of a closure, defaults name their type, match branches with the same value are joined, a `bool` map with one value for both is that value, and a field read with a single key or a `bool` source is an `if`. What a schema itself states gets a narrow `#[allow(..., reason = ...)]` on the generated item: a float bound close to a constant such as `f32(-1.5708..=1.5708)` (`clippy::approx_constant`, which denies by default), enum variants named after their enum or sharing a word, structs of more than three `bool` fields, fields named after their struct, optional fields that may be null (`Option<Option<T>>`) and functions with one part per schema item. Generated send and migration methods document their errors. The generated `attach_dispatch` takes the dispatch as `&Rc<T>` instead of `Rc<T>`: callers pass `&Rc::new(dispatch)`.
- typeport-cli, typedef-commands, typedef-schema, typedef-schema-history, reman-typeport, reman-es-typeport: `typeport generate` reports conflicting outputs before writing. `typeport lock` validates the requested definitions and their open dependencies before locking, and `typeport check` verifies generated notes. The Reman worker reads versions and lock state from `.history/*.data` and recognizes imports across whitespace and comments.
- @typeport/typecast-core, @typeport/typecast-json, @typeport/typecast-stream, Typeport.Typecast.Core, Typeport.Typecast.Json, Typeport.Typecast.Stream: TypeScript and .NET stream readers resume newline searches at the first unread chunk of an incomplete JSON record. Custom envelopes can opt in through `resumeRecord` or `IResumableEnvelope`.
- typecast-json, @typeport/typecast-json, Typeport.Typecast.Json: JSON codecs format and read values with less work, and write the same text. TypeScript uses Node's `Buffer` for base64 where it exists, checks strings with `String.prototype.isWellFormed`, and tries at most three more precisions for a 32-bit float that needs more than six digits. Rust formats 32-bit floats directly, reads integers in one pass, and searches escaped strings with `memchr`. .NET copies strings that require no escaping directly, and escapes others without a `StringBuilder`.
- duplex-core, duplex-driver-stream, duplex-driver-websocket, @typeport/duplex-core, @typeport/duplex-driver-http, @typeport/duplex-driver-stream, @typeport/duplex-driver-websocket: The 16 MiB limit on bytes awaiting transmission now counts the batches a driver has queued but not yet written, through the new `Driver::queued_bytes` (Rust) and `Driver.getQueuedBytes` (TypeScript), which default to 0. The stream drivers report their unwritten bytes, so new writes over a stream whose peer stopped reading fail as `Overload` instead of queueing without limit. A stream driver whose write fails drops its queue and reports no queued bytes.

  WebSocket drivers count outstanding bytes through flush in Rust and while connecting or buffered by the browser in TypeScript. The TypeScript HTTP driver counts queued and in-flight POST bodies, splits requests between complete batches at `maxPostBytes` (16 MiB by default), and creates a queue on reconnect. A single framed batch larger than the configured maximum disconnects the transport.

  When only one channel is sending, both transports can send keyed bundles in order without grouping channels by bundle.
- typeport-generator-rs, typecast-binary, typecast-core, typedef-schema: Rust binary readers decode fixed-width primitive lists in bulk. `Decode` and `BorrowDecode` provide default methods for consecutive items so existing codecs keep their scalar behavior.

  Schema history replay and version comparison index item paths and declaration names. The Rust generator avoids cloning function bodies when checking their formatted length.
- typeport-cli, duplex-core, duplex-cs, duplex-protocol, duplex-rs, duplex-ts, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary, typecast-binary-cs, typecast-binary-layout, typecast-binary-layout-cs, typecast-binary-layout-rs, typecast-binary-layout-ts, typecast-binary-rs, typecast-binary-ts, typecast-core, typecast-json-cs, typecast-json-ts, typecast-rs, typecast-termbase-cs, typecast-termbase-greyscript, typecast-termbase-layout, typedef-cs, typedef-rs, typedef-schema, typedef-schema-definition, typedef-schema-history, typedef-ts, @typeport/typecast-binary, Typeport.Typecast.Binary: Select `string<utf16le>` for UTF-16LE binary fields and Duplex payloads. `string` and `string<utf8>` retain the existing UTF-8 layout and fingerprints. Switching encodings requires a new schema or protocol major. String constraints still count UTF-8 bytes. Rust generator extensions matching `TypeRef::String` or `TypeShape::String` now receive the encoding before the requirements.

## 0.5.1 · 2026-12-16

### Patch changes

- typecast-json-ts, @typeport/typecast-json: Generate valid TypeScript JSON encoders for empty structs, including inherited empty structs.

## 0.5.0 · 2026-12-15

### Patch changes

- duplex-driver-process: `Command::spawn_plain` and `PlainProcess` are removed; start programs as workers with `Command::spawn`.
- typeport-generator-rs, typecast-binary-layout-rs, typedef-rs: The Rust generator no longer fails on a protocol or schema that imports a schema under an alias (`use releases as setup;`) and uses one of its unions or structs with text or lists, such as `union ReleaseTag { Latest, Exact { name: string } }`, in a field, an optional field or a list. It failed with "`Setup.ReleaseTagRef` is not a valid Ident"; the borrowed `ReleaseTagRef` type now has the path of the imported schema's module.

## 0.4.0 · 2026-12-14

### Patch changes

- duplex-driver-process: The host starts plain processes, processes without a duplex transport: `Command::spawn_plain` returns a `PlainProcess` whose standard output lines go to a callback, with standard input null and the same environment, standard error, tree kill, exit and kill on drop as a worker. `Command::hide_window(true)` starts a program without a console window on Windows (`CREATE_NO_WINDOW`); other systems open none. `ProcessThread::start` runs a worker the host started itself, through `Process::from_parts`, on a thread of its own.

## 0.3.0 · 2026-12-14

### Patch changes

- duplex-tokio: Dropping a `CallStream`, or the future of `LocalCaller::call`, now always drops the job without running it again. Before, a job that was woken at the same moment could run once more.
- @typeport/cli: `@typeport/cli` has eight optional `@typeport/cli-<platform>` dependencies at its own version. The package manager installs the one for the current platform, and all eight are released with `@typeport/cli`.
- typeport-cli: Each typeport release publishes the `reman-typeport` worker for schema and protocol folders on all eight platforms, the `reman-catalog.json` catalog for reman 1.1, and `SHA256SUMS` with the checksum of every release asset. The release no longer includes `reman-typeport-worker` or its `reman-plugin.json` manifest.
- reman-typeport: The `schema` and `duplex` ecosystems use the `reman-typeport` worker with reman 1.1. A repository configures `typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"` in `[catalogs]` instead of `[plugins.typeport]`. reman runs the lock command without a shell and passes each folder in `{folders}` as a separate argument.

## 0.1.3 · 2026-12-13

A generated Rust protocol module contains only its local peer's send trait: the provider's module no longer has the client's `<Client>Channel` trait or its impl for `Channel<Client, D, C>`, and the client's module no longer has the provider's. Both peers' `Peer` impls stay, since a channel accesses the remote peer through `Peer::Remote`.

## 0.1.2 · 2026-12-12

The package has a README, which nuget.org shows on its page.

## 0.1.1 · 2026-12-12

`typeport generate` writes GreyScript: the `greyscript` language (the feature `greyscript` of `typeport-cli`, on by default) writes a module per schema with the termbase codec, with the encoders and decoders of the unions its options `encoders` and `decoders` name, a `header`, and `variant_sets` that export the indexes of tagged variants; with the option `runtime`, a target also writes the termbase runtime module once. `typecast-termbase-greyscript` writes the GreyScript code and carries the GreyScript termbase runtime, `GreyScriptCodec::RUNTIME`.

The GitHub release of a version has the reman plugin of typeport, `reman-typeport-worker` for the eight platforms of `typeport` with its manifest `reman-plugin.json`, which serves reman's `duplex` and `schema` ecosystems, beside the `typeport` binaries.

## 0.1.0 · 2026-12-12

First release.
