# Releases

Every crate, npm package and NuGet package has the same version, the Cargo workspace's `[workspace.package] version`,
and they are released together. [`scripts/versions.mjs`](../scripts/versions.mjs) checks this (`make lint` and CI run
`node scripts/versions.mjs check`) and sets a new version everywhere (`node scripts/versions.mjs set 0.2.0`): the
workspace version and the versions of the crates' dependencies on each other, every public `package.json`, and
`<Version>` in [`Directory.Build.props`](../Directory.Build.props) and in the `Directory.Build.props` of each .NET
project folder, which sets the version of its packages; and the workspace version of the reman worker in
[`apps/reman-worker/Cargo.toml`](../apps/reman-worker/Cargo.toml), with its `Cargo.lock`. [`.changes/`](../.changes/README.md) describes how
change files become the change logs.

## A release

1. Set the version, collect the change files, commit, and tag the commit `v<version>`. A release with new crates
   needs a crates.io token in the `release` environment first (see [New crates](#new-crates)).
2. The tag runs [`.github/workflows/release.yml`](../.github/workflows/release.yml), which builds and uploads
   everything without publishing:
   - **versions:** the version check, and that the tag names the workspace version;
   - **binaries:** `typeport-cli` with the `dist` profile (stripped, fat LTO, one codegen unit) for the eight targets of
     [`apps/cli/npm/platforms.json`](../apps/cli/npm/platforms.json), each on a runner of its platform;
   - **packages:** `node scripts/release.mjs pack` packs the 51 crates (`cargo package --workspace`, which also
     builds each from its package), the 12 npm runtime packages (`pnpm pack`, which writes the exact versions of
     `workspace:*` dependencies and replaces `exports` with `publishConfig.exports`: the packages ship `dist/` alone,
     so their published `exports` omit the `source` condition that this repository's tests and tools resolve to
     `src/`), the 8 NuGet runtime packages and the 8 source packages `Typeport.*.Sources`
     (see [Source packages](#source-packages));
     [`apps/cli/npm/scripts/pack.mjs`](../apps/cli/npm/scripts/pack.mjs) packs `@typeport/cli` and its eight platform
     packages; `dotnet pack` of [`Typeport.Tools.csproj`](../apps/cli/nuget/Typeport.Tools.csproj) places each binary
     in `tools/<rid>/`. The artifacts are `crates`, `npm-packages` and `nuget-packages`.
   - **reman worker:** `reman-typeport-worker` ([`apps/reman-worker`](../apps/reman-worker/README.md), a Cargo
     workspace of its own) with the release profile for the same eight targets; the artifact `reman-plugin` has the
     binaries as `reman-typeport-worker-<target>[.exe]` and their manifest `reman-plugin.json`, which
     [`apps/reman-worker/scripts/reman-plugin.mjs`](../apps/reman-worker/scripts/reman-plugin.mjs) writes.
   - **release assets:** the artifact `release-assets` has the files of `reman-plugin` and the binaries as
     `typeport-<target>[.exe]`, the files of the GitHub release.
3. To publish, start the workflow by hand on the tag with the input `publish` set (it defaults to off). After the
   reviewers of the `release` environment approve, the publish jobs run one after the other:
   1. **crates.io:** `rust-lang/crates-io-auth-action` exchanges the job's OIDC token for a short-lived token, unless
      the `release` environment has the secret `CARGO_REGISTRY_TOKEN`, which the job then uses instead (see
      [New crates](#new-crates)); `node scripts/release.mjs publish --only crates` runs `cargo publish --locked` for the
      crates whose version crates.io lacks, in the order of their dependencies, waiting for each to reach the index. On
      a crates.io rate limit (429) it waits until the time crates.io names and publishes the crates still missing.
   2. **npm:** the platform packages, then the runtime packages after the packages they depend on, then
      `@typeport/cli`, each with `npm publish --provenance --access public` and npm's trusted publishing; versions npm
      already has are skipped. The lookup (`npm view <package>@<version> version --prefer-online`) can miss a version
      published moments before, as on a rerun right after an attempt that published it; `npm publish` then fails with
      `E409 Conflict … Cannot publish over previously staged version "<version>"` (or `previously published`), and
      `node scripts/release.mjs npm-publish` counts that version as published. Any other failure stops the job.
   3. **NuGet:** `NuGet/login` exchanges the OIDC token for a short-lived API key; `dotnet nuget push --skip-duplicate`,
      in the order of `node scripts/release.mjs nuget-order` (each package after the packages it depends on),
      pushes the runtime packages and `Typeport.Tools`.
   4. **GitHub:** the files of `release-assets` are attached to the release `v<version>`, which is created when absent;
      assets the release has are not replaced, since repositories pin the SHA-256 of the reman plugin's files in
      `reman.lock`.

   A run that stops part of the way can be started again: each job skips what its registry already has. Each rerun
   of a job waits for the reviewers of the `release` environment to approve it again.

Before a release, `make package` packs the crates, npm runtimes and NuGet runtimes into `target/release-packages`, and
the local tests use this host's binary:

```sh
make test-npm       # @typeport/cli, a TypeScript project, tsc, a round trip, the missing-binary error and the marker
make test-nuget     # Typeport.Tools from a local feed, incremental builds, TypeportOutput and the marker
make test-cargo     # typeport generate rs, the summary language outside the workspace and the marker
make test-packages  # TypeScript, C# and Rust projects built from the packed artifacts alone
```

CI runs them on Linux.

## First publish (local)

The first version of every package is published from the owner's machine with his tokens: crates.io and npm trust a
workflow only for packages that exist. Trusted publishing from the workflow follows. Across the repositories the
order is:

1. **typeport**, below: reman's crates depend on typeport's crates.
2. **reman**, following reman's `docs/releasing.md` ("First publish (local)"): it deletes its `[patch.crates-io]` of
   typeport's crates, then publishes its 19 crates and the GitHub release of `reman-cli`.
3. **typeport's reman worker** builds on the published reman (the last step below).

typeport's steps:

1. **Build the artifacts.** Set the version (`node scripts/versions.mjs set 0.1.0` if it changes), commit, tag the
   commit `v0.1.0` and push both. The tag runs the release workflow, which builds everything without publishing (the
   `publish` input stays off). Download its artifacts:

   ```sh
   gh run download <run id> --dir target/release-artifacts
   ```

   The folder then has `binary-<platform>/` for the eight platforms, `npm-packages/`, `nuget-packages/`, `crates/`
   and, from a run with reman's worker, `reman-plugin/`.
2. **Tokens.** `.env` (ignored by git) lists the variables of [`.env.example`](../.env.example); fill in:
   - `CARGO_REGISTRY_TOKEN`: a crates.io API token with the scopes `publish-new` and `publish-update`;
   - `NPM_TOKEN`: an npm granular access token with read and write permission for the `@typeport` scope (the
     organisation `typeport` must exist);
   - `NUGET_API_KEY`: a nuget.org API key with the scope "Push new packages and package versions" for the glob
     `Typeport.*`;
   - `GITHUB_TOKEN`: a fine-grained personal access token for `ayecue/typeport` with Contents: read and write.

   `node scripts/release.mjs publish` refuses a `.env` that git tracks and names every token its steps need that is
   unset in `.env` and the environment. It passes the tokens without printing them or putting them on a command line: cargo reads
   `CARGO_REGISTRY_TOKEN` from its environment, npm a temporary `.npmrc` of `${NPM_TOKEN}` that is deleted
   afterwards, and NuGet's key and the GitHub token travel in HTTP headers of the script's own requests.
3. **Dry run:** `make publish PUBLISH_FLAGS=--dry-run` (or `node scripts/release.mjs publish --artifacts
   target/release-artifacts --dry-run`). It checks the tokens and the artifacts, looks every version up in the
   registries, and prints each step: the `cargo publish --locked --package …` of the crates crates.io lacks, the
   `npm publish` of each tarball npm lacks (the platform packages, then the runtimes after their dependencies, then
   `@typeport/cli`), each NuGet package to push, and the assets of the GitHub release `v0.1.0`: the binaries as
   `typeport-<target>[.exe]` and the files of `reman-plugin/`.
4. **Publish:** `make publish`, at the commit of the tag (the script refuses another commit). The steps run in that
   order and each skips what its registry has, so a run that stops part of the way can run again.
   - **crates.io:** like `pack`, `cargo publish` first deletes the unpacked copies of the workspace's crates in
     `$CARGO_HOME/registry/src/-<hash>` and builds in a target folder of its own, `target/publish`, so its
     verification doesn't reuse stale sources or builds of the same version. crates.io
     [limits new crates](https://crates.io/docs/rate-limits) to a burst of 5, then 1 per 10 minutes: past the burst,
     `cargo publish` stops with `429 Too Many Requests … Please try again after <date> GMT`, and the script waits
     until that time (plus 5 seconds) and runs `cargo publish` again for the crates the index lacks. Its message names
     the limit of the response: new crates or updates to existing crates. Any other failure stops it. A first publish
     of N new crates takes about (N − 5) × 10 minutes: about 7 hours for typeport's 47.
   - **npm:** `npm publish --provenance=false`. The packages' `publishConfig.provenance` is `true` for the workflow,
     and provenance needs the OIDC token of a CI job, so a local `npm publish` fails without the flag (an environment
     variable doesn't override `publishConfig`). These first versions carry no provenance; it arrives with publishing
     from the workflow.
5. **reman** follows (reman's `docs/releasing.md`).
6. **The reman worker.** `apps/reman-worker` depends on reman's crates from crates.io, with no `[patch]`; its
   `Cargo.lock` pins them. The release workflow's reman worker job builds it from them: it checks out no reman and
   needs no token. A typeport release made before reman's crates were published has no `reman-plugin/`.

## Trusted publishing afterwards

Once every package exists, the workflow publishes with short-lived tokens:

- **GitHub:** an environment `release` (Settings, Environments) with required reviewers and, optionally, a rule that
  allows only `v*` tags to deploy to it. A repository variable `NUGET_USER` with the nuget.org account name that owns
  the packages.
- **crates.io:** for each of the 51 crates, Settings, Trusted Publishing: the repository `ayecue/typeport`, the
  workflow `release.yml` and the environment `release`.
- **npm:** for each of the 21 packages, Settings, Trusted Publisher: GitHub Actions, `ayecue/typeport`, `release.yml`,
  environment `release`, with "npm publish" checked under **Allowed actions**; and set publishing access to require
  two-factor authentication and disallow tokens. Without the allowed action, provenance signing succeeds and the
  registry then refuses the upload with `403 … OIDC permission denied for this action`.
- **NuGet:** on nuget.org, Trusted Publishing: a policy for the owner `NUGET_USER`, the repository owner `ayecue`, the
  repository `typeport`, the workflow `release.yml` and the environment `release`. Optionally, reserve the ID prefix
  `Typeport.` for the account.

While the repository is private, nuget.org activates a policy for it only for a limited time, and the arm64 runners of
the binaries job (`ubuntu-24.04-arm`, `windows-11-arm`) are free only for public repositories; the setup is done once
the repository is public.

Then **revoke the tokens** of the first publish (the crates.io API token, the npm granular token, the nuget.org API
key and the GitHub personal access token) and empty `.env`.

## New crates

crates.io's trusted publishing publishes versions of existing crates only: for a crate it lacks, `cargo publish` in the
workflow stops with `403 Forbidden: Trusted Publishing tokens do not support creating new crates`, and the crates after
it in the order stay unpublished. A release that adds crates, such as `duplex-driver-process` in 0.2.0, therefore
publishes with a token once:

1. Create a crates.io API token with the scopes `publish-new` and `publish-update`, and store it as the secret
   `CARGO_REGISTRY_TOKEN` of the environment `release` (Settings, Environments, `release`).
2. Release as usual: push the tag, then start the release workflow by hand on the tag with `publish` and approve the
   `release` environment. While the secret exists, the job "Publish to crates.io" skips the exchange of its identity
   (`crates-io-auth-action`) and gives the secret to `cargo publish`, as it does the exchanged token; the workflow
   never prints it. crates.io allows a burst of 5 new crates and 30 new versions, then 1 new crate per 10 minutes and
   1 new version per minute.
3. Configure trusted publishing for each new crate (see [Trusted publishing afterwards](#trusted-publishing-afterwards)).
4. Delete the secret from the environment and revoke the token on crates.io. The next release exchanges the job's
   identity again.

The crates can also be published from the owner's machine instead, with the crates.io token in `.env`, before the
workflow publishes npm, NuGet and the GitHub release:

1. Merge the release commit and push it. On that commit, create the tag without pushing it: `git tag v<version>`.
2. Publish the crates from the tagged commit:

   ```sh
   node scripts/release.mjs publish --only crates --dry-run   # the cargo publish it would run
   node scripts/release.mjs publish --only crates             # or: make publish PUBLISH_FLAGS="--only crates"
   ```

   `--only` selects steps of `crates`, `npm`, `nuget` and `github`; the crates step needs neither artifacts nor the
   other tokens. The script waits by itself after each `429 Too Many Requests`.
3. Push the tag (`git push origin v<version>`). The release workflow builds everything; start it again by hand on the
   tag with `publish` and approve the `release` environment. Its crates.io job finds every crate on crates.io and
   publishes none; npm, NuGet and the GitHub release follow through trusted publishing.
4. Configure trusted publishing for the new crates.

The script publishes only from the commit of the release tag, crates included; the tag is created first and pushed
only after the crates are on crates.io. With that order the script needs no other check: the crates come from exactly
the commit the tag names, and the tag reaches GitHub, which starts the release workflow, only once crates.io has the
version. Until the tag is pushed, a failed local run can be fixed with a new commit and the tag moved to it, as long as
crates.io has none of the crates yet.

npm's trusted publishing has the same limit for new packages. nuget.org's trusted publishing policies push new package
IDs when their scope allows new packages.

## Source packages

Unity loads one assembly per plugin, so a plugin compiles the runtimes into its own assembly instead of referencing
their DLLs. `Typeport.Typedef.Core.Sources`, `Typeport.Typecast.{Core,Binary,Json,Stream,Termbase}.Sources`,
`Typeport.Duplex.Core.Sources` and `Typeport.Duplex.Driver.Stream.Sources` carry the `.cs` files of their projects as
content files with the build action `Compile`, under `contentFiles/cs/any/<project>/`, and no assembly; each depends on
the source packages of the projects its project references, with `include="All"` so that their content files reach the
project too. Their projects are `libs/*/dotnet/<project>/sources/*.Sources.csproj`, beside each `src/`. Each NuGet
package of a library has its source package, and `make test-packages` fails for one without; `Typeport.Tools`, which
has the `typeport` binaries and MSBuild targets and no library, is the one exception
([`scripts/source-packages.mjs`](../scripts/source-packages.mjs)). A plugin references the source packages it uses and
sets `LangVersion` to `latest`, as the runtimes' projects do:

```xml
<PropertyGroup>
  <TargetFramework>netstandard2.1</TargetFramework>
  <LangVersion>latest</LangVersion>
</PropertyGroup>

<ItemGroup>
  <PackageReference Include="Typeport.Duplex.Core.Sources" Version="0.2.0" />
  <PackageReference Include="Typeport.Typecast.Json.Sources" Version="0.2.0" />
</ItemGroup>
```

`make test-packages` builds such a netstandard2.1 library with generated code and a `TcpProvider` that accepts a
`StreamDriver`, and runs it from an application that has no Typeport assembly.

## Signing

Nothing is signed yet.

- **macOS:** binaries that npm or NuGet extracts carry no quarantine attribute, so Gatekeeper doesn't check them, but a
  binary downloaded by a browser would be blocked. Signing needs an Apple Developer ID Application certificate in the
  runner's keychain, `codesign --options runtime --timestamp` on each binary, and notarization with
  `xcrun notarytool submit` (a bare binary can't be stapled; Gatekeeper looks the ticket up online).
- **Windows:** unsigned binaries run, but SmartScreen and Defender may warn about new, unknown files. Authenticode
  signing needs a code-signing certificate (an OV or EV certificate in a hardware token or cloud HSM, or Azure Trusted
  Signing) and `signtool sign /fd sha256 /tr <timestamp server> /td sha256` on each `typeport.exe`, before packing.
- **Packages:** npm provenance (`npm publish --provenance`, with the job's `id-token: write`) records the workflow that
  built each package. nuget.org signs every package it accepts; an author signature additionally needs a code-signing
  certificate and `dotnet nuget sign`.
