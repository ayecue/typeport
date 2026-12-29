# Integration tests

Run `make test-integration` from the repository root (`node --test tests/compatibility.test.mjs`).

## Bidirectional file-exchange suites

Each suite reads shared instruction vectors under `tests/*/vectors/` and exchanges files in a fresh temporary directory across all three runtimes: Rust writes → .NET reads & writes → TypeScript reads & writes → .NET reads TypeScript → Rust reads back both .NET and TypeScript outputs.

| Suite                   | Shared vectors & fixtures                                                                                                                               |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Generator](generator/) | Generated files against compiled bindings across Rust/.NET/TS, enum ordering, and unknown members                                                       |
| [Typedef](typedef/)     | [compatibility.json](typedef/vectors/compatibility.json): field tags, nullable overlays, minor upgrades                                                 |
| [Typecast](typecast/)   | [compatibility.json](typecast/vectors/compatibility.json) & [termbase/](typecast/termbase/): i64, UTF-16, complex binary/JSON structs & unions, `RecordStream` (`LengthEnvelope` + NDJSON), Termbase |

## Cross-language live Duplex E2E matrix & schema checks

Shared [Duplex fixtures](duplex/fixtures/) and [scenarios](duplex/scenarios/) are validated via `Ajv2020` against [duplex/schema/](duplex/schema/), and three thin runtime actors built on `duplex-test-support` execute the [e2e.json](duplex/vectors/e2e.json) instruction vector across Rust, .NET, TypeScript, and Chromium:

### Multiplexed full suite (6 pairs × 12 transports = 72 tests)

On a single multiplexed transport per run (covering **Stdio / Process**, **TCP** cleartext / Noise / **TLS 1.3**, **HTTP `long-poll` / `events` / `stream`** cleartext / Noise, and **WebSocket** cleartext / Noise):

- **Calculator**: unary `Add`, concurrent `Divide` with reverse `Confirm` callback + `ByZero` / `Refusal` failures, 16 KiB fragmented `Log` notification, multi-window download stream `Count(64)` (`streamWindow = 8`), multi-window upload stream `Sum(40)`, mid-stream `Count(500)` cancellation + recovery (`Add`).
- **Login**: custom `Credentials` handshake with typed `Session` acknowledgment + `Whoami` RPC.
- **Tracking**: snapshot `Position` updates + `Event` notification + `Echo` RPC.
- **Vault (`security authenticated`)**: succeeds (`Reveal`) over Noise-authenticated transports and rejects cleartext/TLS-only transports with `ErrorCode::Insecure`.

### Negative handshake & security suites (6 pairs × 5 scenarios = 30 tests)

- **Login denials**: typed `Denial::WrongToken` and `Denial::UnknownUser` refusals over TCP.
- **Untrusted pinned Noise key**: rejected on TCP+Noise, HTTP `long-poll`+Noise, and WebSocket+Noise.

### Protocol evolution & 3-hop relay suites (20 tests)

- **v1 → v2 migration & version refusal (12 tests)**: each of the [six cross-runtime pairs](duplex/actors.mjs) runs a v1 client against a migrating v2 provider and a strict v2 provider. The strict provider refuses the connection with `VersionMismatch` and `VersionRefusal` diagnostics.
- **3-hop `duplex-relay` (8 tests)**: `Client A → Relay B → Provider C` across all 3 runtimes (`Rust` & `TS` relays) over TCP cleartext and hop-by-hop Noise.

### Browser (Chromium) E2E suite (3 providers × 8 transports = 24 tests)

Real Chromium via Playwright executing the full 4-protocol multiplexed workload against Rust, .NET, and TypeScript providers over HTTP (`long-poll`, `events`, `stream`) and WebSocket, cleartext and Noise.

`make generate` updates checked-in bindings. Package suites also read the shared [Duplex scenarios](duplex/scenarios/), [binary fixtures](duplex/fixtures/) and [Termbase cases](typecast/termbase/).

## Installed packages

`make test-packages` builds a local feed in a clean checkout and runs [consumer projects](packages/) against it. The tests cover CLI generation, role dependencies, API compatibility, codec and request round trips, and .NET source packages.

- `make test-cargo` uses workspace crates. `make test-npm` and `make test-nuget` pack their own artifacts.
- `node tests/packages/run.mjs --retain` keeps the feed and projects in the printed directory.
- `node tests/packages/run.mjs --packages <folder>` reuses an existing feed.
