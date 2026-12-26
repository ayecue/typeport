# Releases

Every crate, npm package and NuGet package of typeport has the same version and is released together.
[reman](https://github.com/ayecue/reman) prepares and publishes the releases.

## Published packages and assets

- **crates.io:** the 76 crates, among them `typeport-cli`, the `typeport` command.
- **npm:** the 39 runtime packages `@typeport/*` (34 in `libs/duplex/ts`, 4 in `libs/typecast/ts` and 1 in
  `libs/typedef/ts`), `@typeport/cli` and its 8 platform packages `@typeport/cli-<platform>`, which carry the `typeport`
  binary.
- **NuGet:** the 36 runtime packages `Typeport.*` (30 in `libs/duplex/dotnet`, 5 in `libs/typecast/dotnet` and 1 in
  `libs/typedef/dotnet`), their 36 source packages `Typeport.*.Sources` (see [Source packages](#source-packages)) and
  `Typeport.Tools`, the `typeport` binaries with their MSBuild targets.
- **GitHub:** the release `v<version>` with the `typeport` binary for each platform (`typeport-<target>[.exe]`), the
  reman worker for schema and protocol folders on each platform (`reman-typeport-<target>[.exe]`), its catalog
  `reman-catalog.json`, and `SHA256SUMS` with the checksum of every asset.

## Change files

Describe each package change in a change file; the pull request's "Release check" requires one:

```sh
reman change rs/typedef-core:minor -m "What changed, for the users of the package."
```

The change level is `major`, `minor` or `patch`, or `none` for a change that needs no release. Because all packages are
released together, one change file for the affected package is enough. [.changes/README.md](../.changes/README.md)
shows the format.

## Release process

1. In the pull request, `reman release prepare` updates package versions from the change files, writes the change logs,
   and moves the change files into `.changes/<date>/`. Commit the result as "Release <version>".
2. Merging the pull request into `main` starts the "Release" workflow. After a required reviewer approves the `release`
   environment deployment, the workflow publishes to crates.io, npm and NuGet, then creates the tag `v<version>` and
   the GitHub release.
3. If a release fails, for example because of a registry's rate limit, rerun its jobs. Only missing packages and assets
   are published.

If another release pull request merges first, the package versions on `main` will be newer than those in your branch.
Rebase onto `main`, delete your "Release" commit and run `reman release prepare` again.

You can also run "Release" manually on `main` (Actions, Release, Run workflow). The `dry-run` input is enabled by
default; it lists what would be published without publishing it.

## New packages

Trusted publishing can only update existing crates.io and npm packages. The first release of a new crate or npm package
requires a token:

1. Store a crates.io API token (scopes `publish-new` and `publish-update`) as the secret `CARGO_REGISTRY_TOKEN`, or an
   npm token that can publish new packages of `@typeport` as the secret `NPM_TOKEN`, in the environment `release`.
2. Merge the release.
3. Set up trusted publishing for the new package (below), then delete the secret and revoke the token.

NuGet publishes new `Typeport.*` packages without a token.

## Repository settings

- **Environment `release`** (Settings, Environments): the required reviewers, and the deployment branch `main`.
- **Branch protection of `main`:** pull requests only, the required check "Release check", and branches up to date
  before merging.
- **Trusted publishing**, for the repository `ayecue/typeport`, the workflow `release.yml` and the environment
  `release`: on crates.io for each crate (Settings, Trusted Publishing), on npm for each package (Settings, Trusted
  Publisher, with "npm publish" allowed), and on nuget.org a policy for the owner that the repository variable
  `NUGET_USER` names.

## Manual publishing

Store the tokens from [.env.example](../.env.example) in `.env` and download the `release-packages` artifact from a
"Release" run. Then run these commands from the release commit's checkout:

```sh
reman release publish --env-file .env --packages <folder> --dry-run
reman release publish --env-file .env --packages <folder>
```

## Source packages

Unity loads one assembly per plugin, so a plugin compiles the runtimes into its own assembly instead of referencing
their DLLs. `Typeport.Typedef.Core.Sources`, `Typeport.Typecast.{Core,Binary,Json,Stream,Termbase}.Sources` and one
`Typeport.Duplex.*.Sources` for each [Duplex library](../libs/duplex/dotnet/README.md#packages) contain the `.cs` files of
their projects as content files with the build action `Compile`, and no assembly. Each depends on the source packages of
the projects its project references, with `include="All"` so that their content files reach the project too.

Most packages place files under `contentFiles/cs/any/<project>/`. The HTTP and WebSocket provider drivers, both worker
drivers and `Typeport.Duplex.Transport.Worker.Sources` have two complete groups: `contentFiles/cs/netstandard2.1/<project>/`
and `contentFiles/cs/net10.0/<project>/`. Only the second contains the ASP.NET Core and child process adapters from
`src/Desktop/`. NuGet selects the group for the plugin's target framework.

The projects are `libs/*/dotnet/<project>/sources/*.Sources.csproj`, beside each `src/`. A Duplex source package without
its own `sources/README.md` packs the README of its library. Each NuGet package of a library has its source package, and
`make test-packages` fails for one without; `Typeport.Tools`, which has the `typeport` binaries and MSBuild targets and no
library, is the one exception ([`scripts/source-packages.mjs`](../scripts/source-packages.mjs)).

A plugin references the source packages it uses and sets `LangVersion` to `latest`, as the runtimes' projects do. Choose
either the assembly or the sources of a Duplex library: a project that receives both fails with `TPD002`.

```xml
<PropertyGroup>
  <TargetFramework>netstandard2.1</TargetFramework>
  <LangVersion>latest</LangVersion>
</PropertyGroup>

<ItemGroup>
  <PackageReference Include="Typeport.Duplex.Provider.Sources" Version="1.0.0" />
  <PackageReference Include="Typeport.Duplex.Provider.Driver.Stream.Sources" Version="1.0.0" />
  <PackageReference Include="Typeport.Typecast.Json.Sources" Version="1.0.0" />
</ItemGroup>
```

`make test-packages` builds such a netstandard2.1 library with generated code and both roles of a protocol over TCP, and
runs it from an application that has no Typeport assembly.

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
