# Integration tests

Run `make test-integration` from the repository root. Each suite exchanges files in a fresh temporary directory. Rust and TypeScript each write inputs that .NET reads. TypeScript also reads the .NET result. Each runtime also checks fixed values and invalid input.

The generated TypeScript client starts Rust and .NET providers over standard I/O. Three concurrent requests check reverse confirmation, quotient and remainder, refusal, division by zero and clean shutdown.

| Suite                   | Checks                                                                             |
| ----------------------- | ---------------------------------------------------------------------------------- |
| [Duplex](duplex/)       | Protocol fingerprint, message ID, division request, quotient and invalid flags     |
| [Generator](generator/) | Generated files against compiled bindings, enum ordering and unknown members       |
| [Typedef](typedef/)     | Field tags, nullable overlays, defaults, minor upgrades and unavailable members    |
| [Typecast](typecast/)   | Signed 64-bit JSON and binary, truncation, overflow, UTF-8 and UTF-16LE validation |

`make generate` updates checked-in bindings. Package suites also read the shared [Duplex scenarios](duplex/scenarios/), [binary fixtures](duplex/fixtures/) and [Termbase cases](typecast/termbase/).

## Installed packages

`make test-packages` builds a local feed in a clean checkout and runs [consumer projects](packages/) against it. The tests cover CLI generation, role dependencies, API compatibility, codec and request round trips, and .NET source packages.

- `make test-cargo` uses workspace crates. `make test-npm` and `make test-nuget` pack their own artifacts.
- `node tests/packages/run.mjs --retain` keeps the feed and projects in the printed directory.
- `node tests/packages/run.mjs --packages <folder>` reuses an existing feed.
