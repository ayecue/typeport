# Releases

Each Rust, npm and NuGet package has its own version. A release contains the changed packages and the packages that depend on them. [Release metadata](../.changes/release.toml) records package versions.

The [reman configuration](../reman.toml) defines two groups with a shared version: the CLI packages, and Duplex Core, Client and Provider for .NET. Each `.Sources` package names its library in `uses`, so a change to the library releases both.

## Prepare and publish

1. Review the [change files](../.changes/README.md) in `.changes/pending/` and run `scripts/install-workers.sh`.
2. Run `reman release prepare`, then `reman check`. Inspect versions, changelogs and archived entries.
3. Run `make lint test`. Commit the release changes separately. Run `make test-packages` from the clean commit.
4. Merge through a pull request after **Release check** passes. Approve deployment to the `release` environment.
5. Verify the packages and tags. The [release workflow](../.github/workflows/release.yml) uploads the CLI binaries to the GitHub release `v<version>`. It uploads the reman workers and `reman-catalog.json` to `reman-typeport/v<version>`, the latest release on GitHub. Each release contains `SHA256SUMS`.

If another release lands first, rebase, remove the obsolete release commit and prepare again. Rerun a failed workflow to publish missing artifacts. A manual run on `main` defaults to `dry-run`.

## Registry access

Restrict the `release` environment to `main` and require reviewer approval. Configure trusted publishing for `ayecue/typeport`, `release.yml`, environment `release`. Set `NUGET_USER` to the NuGet owner.

For a new crate, set `CARGO_REGISTRY_TOKEN` with `publish-new` and `publish-update` in that environment. For a new npm package, set `NPM_TOKEN` with publish access to `@typeport`. After the first release, configure trusted publishing for each new package, remove the secrets and revoke the tokens.

For a manual recovery, download `release-packages` from the matching workflow and configure `.env` using [.env.example](../.env.example). Review `reman release publish --env-file .env --packages <folder> --dry-run` from the release commit before removing `--dry-run`.

## Source packages

Each .NET runtime ships an assembly and a `.Sources` package. Use `.Sources` to compile the runtime into a plugin:

```xml
<PropertyGroup>
  <TargetFramework>netstandard2.1</TargetFramework>
  <LangVersion>latest</LangVersion>
</PropertyGroup>
<ItemGroup>
  <PackageReference Include="Typeport.Duplex.Provider.Sources" Version="1.0.0" />
  <PackageReference Include="Typeport.Duplex.Provider.Driver.Stream.Sources" Version="1.0.0" />
</ItemGroup>
```

NuGet compiles the selected `contentFiles/cs/` group and its transitive source dependencies. ASP.NET Core and child-process adapters require `net10.0`. Mixing source and assembly variants of the same Duplex library fails with `TPD002`.

Add each `sources/*.Sources.csproj` beside its library's `src/` project and include both in `Typeport.slnx`. The [NuGet tests](../tests/packages/nuget.test.mjs) compare public APIs and run a plugin without Typeport DLLs. `Typeport.Tools` ships the CLI and MSBuild targets only.

## Signing

The CLI binaries are unsigned. Browser downloads may trigger Gatekeeper or SmartScreen. npm provenance identifies the publishing workflow. NuGet signs accepted packages.
