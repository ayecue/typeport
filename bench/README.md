# Benchmarks

Run from the repository root. Each suite has `dotnet`, `rs` and `ts` directories: [Duplex](duplex/), [Generator](generator/), [Typedef](typedef/) and [Typecast](typecast/).

Use Node 26. Build the CLI before measuring C# or TypeScript generation. The TypeScript client comparisons also need the Rust and .NET calculator servers.

```sh
cargo build --release -p typeport-cli
cargo build --release -p typeport-bench-duplex --example clients
dotnet build bench/duplex/dotnet -c Release
pnpm install --frozen-lockfile
```

## Rust

```sh
cargo bench -p typeport-bench-duplex --bench channel
cargo bench -p typeport-bench-duplex --bench drivers
cargo bench -p typeport-bench-duplex --bench security
cargo bench -p typeport-bench-generator --bench generation
cargo bench -p typeport-bench-typedef --bench schema
cargo bench -p typeport-bench-typecast --bench binary
cargo bench -p typeport-bench-typecast --bench json
cargo bench -p typeport-bench-typecast --bench termbase
cargo bench -p typeport-bench-typecast --bench stream
```

[Criterion](https://bheisler.github.io/criterion.rs/book/) writes measurements under `target/criterion`. For sampling, run `cargo bench -p typeport-bench-generator --bench generation -- rs/declarations --profile-time 10`. This runs the selected case for ten seconds without statistical analysis. Attach a CPU profiler to the benchmark executable printed by Cargo. The workspace includes line tables for source locations.

## .NET

```sh
dotnet run -c Release --project bench/duplex/dotnet -- --list flat
dotnet run -c Release --project bench/duplex/dotnet -- --filter '*ExchangeNotifications*' --job Short
dotnet run -c Release --project bench/typecast/dotnet -- --filter '*'
```

BenchmarkDotNet reports managed allocations and collects CPU samples in a separate run. Look in `BenchmarkDotNet.Artifacts` for the reports, EventPipe traces and Speedscope files.

`ExchangeNotifications` measures a batch of concurrent clients. Each sends one log and checks the progress reply. `large` adds a background transfer. `unread` leaves background replies in the socket. The local server contributes to process allocations.

## TypeScript

```sh
pnpm bench bench/typecast/ts
pnpm bench bench/duplex/ts/clients/notifications
pnpm bench:profile bench/typedef/ts/pattern
pnpm bench:profile bench/duplex/ts/clients/notifications -t 'notify 10 clients with encryption none'
```

[Vitest](https://vitest.dev/guide/benchmarking) runs Tinybench with native module imports. `bench:profile` writes Node CPU profiles to `target/profiles`. Open a `.cpuprofile` file in DevTools. `-t` selects a test and all its comparisons. Profiles include worker startup, warmup and measurement. Node servers produce separate profiles. Profile Rust and .NET servers with their own tools. The TLS comparison uses `TLS_AES_256_GCM_SHA384`. Set `TLS_CIPHER` to select another TLS 1.3 suite.

The client pool reports total exchanges per second and Jain’s fairness index across foreground clients. A value of 1 means every client completed the same number of exchanges. The Vitest table reports per-exchange latency and rate. For 500 concurrent requests, compare 500 clients with one request each, 100 with five or 50 with ten. The foreground clients share one Node thread. Measure server CPU and peak memory separately.

The [request suite](duplex/ts/clients/requests.bench.mts) times large requests directly. On macOS, the TLS 1.3 comparison runs against Node and Rust because the .NET server uses Apple SecureTransport.

The [background suite](duplex/ts/clients/background.bench.mts) times small requests alongside large transfers. It compares .NET, Rust with owned or borrowed requests, and three Node configurations: one server, four workers sharing a port, and separate servers for small and large requests.

## Code generation

The .NET and TypeScript suites measure the CLI process from launch to file output. Their profilers record the calling process. To inspect the generator itself, profile the Rust `generation` benchmark with the `cs/declarations` or `ts/declarations` filter.
