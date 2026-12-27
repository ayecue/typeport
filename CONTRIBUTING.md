# Contributing

Use Rust stable, nightly rustfmt, cargo-nextest, Node 26, pnpm, .NET SDK 10 and [reman](https://github.com/ayecue/reman) 1.3. Run these commands from the repository root:

```sh
cargo install reman-cli --version 1.3.0 --locked
make install
scripts/install-workers.sh
```

`make install` installs workspace dependencies, Chromium and .NET tools. Reinstall the workers after editing [apps/reman-worker](apps/reman-worker/), which uses its own Cargo workspace.

## Checks

| Command              | Scope                                                                                |
| -------------------- | ------------------------------------------------------------------------------------ |
| `make generate`      | Regenerate checked-in test bindings after changing schemas, protocols or generators. |
| `make format`        | Apply rustfmt, ESLint, Prettier and CSharpier.                                       |
| `make lint`          | Check formatting, Clippy, definition histories and release metadata.                 |
| `make test`          | Run workspace tests, TypeScript type checks and [integration tests](tests/).         |
| `make test-packages` | Build and use packed Cargo, npm and NuGet artifacts from a clean checkout.           |
| `make lint-op`       | Check naming, layout and comments using the adjacent `../op-lint` checkout.          |

Keep unit tests with the package. Cover the normal result and relevant limits, failures and cleanup. Put shared inputs and compatibility tests in [tests](tests/). Put performance measurements in [bench](bench/).

Unset `UPDATE_RS`, `UPDATE_TS`, `UPDATE_CS` and `UPDATE_GREYSCRIPT` to check generated files. Any value, including `0`, enables regeneration for that language.

Add a [change file](.changes/README.md) for package changes. Review generated diffs and run `make lint test` before submitting. See [CI](.github/workflows/ci.yml) for platform-specific checks.
