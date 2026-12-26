# typeport

Versioned types and protocols, defined once and used from Rust, TypeScript and C#.

- **typedef**: a schema language for structs, unions, enumerations, constants and tags. Each schema folder records a
  history of its versions: a minor only appends, everything else is a new major with a migration from the previous
  one. Generators write the declarations of a major in each language. [libs/typedef/](libs/typedef),
  [docs/schemas.md](docs/schemas.md), [docs/history.md](docs/history.md)
- **typecast**: the codecs of typedef values (binary, JSON and termbase) and records of byte streams, with generators
  that add the codecs to the generated declarations. [libs/typecast/](libs/typecast), [docs/codecs.md](docs/codecs.md)
- **duplex**: protocols between a client and a provider, with request/response and streaming messages, handshakes,
  version negotiation, health checks and security, over streams, HTTP, WebSocket, workers or memory.
  [libs/duplex/](libs/duplex), [docs/protocols.md](docs/protocols.md), [libs/duplex/SPEC.md](libs/duplex/SPEC.md)

```text
use typedef 1.0;

struct Settings {
    name: string(1..=32),
    max_chars: u32 = 160000,
    level: Level = Info,
}

enum Level { Info, Warning, Error }
```

```sh
# Writes src/generated/settings.rs, checked in like the TypeScript and C# files; --check fails when it is stale.
typeport generate rs schemas/settings --codec json --out src/generated
```

## Packages

|                        | Rust (crates.io)                                              | TypeScript (npm)                                                                       | C# (NuGet)                              |
| ---------------------- | ------------------------------------------------------------- | -------------------------------------------------------------------------------------- | --------------------------------------- |
| typedef runtime        | `typedef-core`                                                | `@typeport/typedef-core`                                                               | `Typeport.Typedef.Core`                 |
| Binary codec           | `typecast-binary`                                             | `@typeport/typecast-binary`                                                            | `Typeport.Typecast.Binary`              |
| JSON codec             | `typecast-json`                                               | `@typeport/typecast-json`                                                              | `Typeport.Typecast.Json`                |
| Termbase codec         | `typecast-termbase`                                           |                                                                                        | `Typeport.Typecast.Termbase`            |
| Byte-stream records    | `typecast-stream`                                             | `@typeport/typecast-stream`                                                            | `Typeport.Typecast.Stream`              |
| Codec contracts        | `typecast-core`                                               | `@typeport/typecast-core`                                                              | `Typeport.Typecast.Core`                |
| Duplex runtime         | `duplex-core`, `duplex-transport`, `duplex-channel`           | `@typeport/duplex-core`, `-transport`, `-channel`                                      | `Typeport.Duplex.{Core,Transport,Channel}` |
| Client                 | `duplex-client`                                               | `@typeport/duplex-client`                                                              | `Typeport.Duplex.Client`                |
| Provider               | `duplex-provider`                                             | `@typeport/duplex-provider`                                                            | `Typeport.Duplex.Provider`              |
| Delivery contracts     | `duplex-strategy`, `duplex-{client,provider}-strategy`        | `@typeport/duplex-strategy`, `@typeport/duplex-{client,provider}-strategy`             | `Typeport.Duplex.Strategy`, `Typeport.Duplex.{Client,Provider}.Strategy` |
| Ordered batch planner  | `duplex-strategy-batch`, `duplex-{client,provider}-strategy-batch` | `@typeport/duplex-strategy-batch`, `@typeport/duplex-{client,provider}-strategy-batch` | `Typeport.Duplex.Strategy.Batch`, `Typeport.Duplex.{Client,Provider}.Strategy.Batch` |
| Keyed snapshots        | `duplex-{client,provider}-strategy-snapshot`                  | `@typeport/duplex-{client,provider}-strategy-snapshot`                                 | `Typeport.Duplex.{Client,Provider}.Strategy.Snapshot` |
| Stream driver          | `duplex-{client,provider}-driver-stream`                      | `@typeport/duplex-{client,provider}-driver-stream`                                     | `Typeport.Duplex.{Client,Provider}.Driver.Stream` |
| Security               | feature `security` of the driver crates                       | `@typeport/duplex-security`                                                            | `Typeport.Duplex.Security`              |
| Other drivers          | `duplex-{client,provider}-driver-{http,websocket,worker}`     | `@typeport/duplex-{client,provider}-driver-{http,websocket,worker}`                    | `Typeport.Duplex.{Client,Provider}.Driver.{Http,WebSocket,Worker}` |
| Relays                 | `duplex-relay`, `duplex-local-messaging`                      | `@typeport/duplex-relay`, `-local-messaging`                                           |                                         |
| Monitoring             | `duplex-event-log`, `duplex-metrics-{channel,transport}`      | `@typeport/duplex-event-log`, `@typeport/duplex-metrics-{channel,transport}`           | `Typeport.Duplex.EventLog`, `Typeport.Duplex.Metrics.{Channel,Transport}` |
| The `typeport` command | `typeport-cli`                                                | `@typeport/cli`                                                                        | `Typeport.Tools` (with MSBuild targets) |
| Generation             | `typeport-generator-core`, `-ts`, `-cs`, `-rs`, `-greyscript` |                                                                                        |                                         |
| Test support           | `duplex-test-support`                                         |                                                                                        |                                         |

All C# libraries target `netstandard2.1`. The [desktop adapters](libs/duplex/dotnet/README.md) for ASP.NET Core and
child processes require `net10.0`. Each library has a matching `Typeport.*.Sources` package for projects that compile
it into their own assembly, such as [Unity plugins](docs/releasing.md#source-packages).

The generator crates of each
language (`typedef-{rs,ts,cs}`, `typecast-*-{rs,ts,cs}`, `typecast-termbase-greyscript`, `duplex-{rs,ts,cs}`) write the
code, and `typeport-generator-{ts,cs,rs,greyscript}` compose them for `typeport generate`.

## The `typeport` command

`typeport` records the versions of schema and protocol folders in their `.history` folders, and generates code from
them:

```sh
cargo install --path apps/cli
typeport status|commit|lock|check|show|diff <folders>
typeport generate [ts|cs|rs|greyscript] [folders] [--check]
```

[docs/history.md](docs/history.md) describes the workflow and the history format, [docs/generation.md](docs/generation.md)
`typeport.toml`, the npm and MSBuild packages, generated Rust modules, the version marker of generated code and how to
add a language.

## reman worker

[reman](https://github.com/ayecue/reman) versions and releases schema and protocol folders through typeport's worker,
`reman-typeport`, which each typeport release publishes with a catalog for reman.
[apps/reman-worker/README.md](apps/reman-worker/README.md) describes the configuration.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) describes the repository, its checks and change files;
[docs/releasing.md](docs/releasing.md) describes releases.

## License

MIT, see [LICENSE](LICENSE).
