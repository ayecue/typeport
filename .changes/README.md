# Change files

Each change that a release note should mention adds a file here, `<date>/<slug>.md`:

```md
---
rs/typedef-schema: minor
ts/@typeport/typedef-core: patch
---

What changed, in a sentence or two, for the users of the listed projects.
```

The front matter lists each project the change affects, by language and name (`rs/<crate>`, `ts/<package>`,
`dotnet/<project>`, `duplex/<definition folder>`), with the version bump it needs: `major`, `minor`, `patch`, or `none`
for a change that needs no release. `node scripts/versions.mjs check` (part of `make lint`) rejects unknown projects and
bumps.

All crates, npm packages and NuGet packages share one version, the Cargo workspace's, and are released together. A
release takes the largest bump of its change files, sets the new version everywhere with
`node scripts/versions.mjs set <version>`, collects the files into the `CHANGELOG.md` of each listed project under that
version, and removes them; a project without changes gets the version without a change log entry. Until the release
tool is part of this repository, releases are prepared by hand from these files.
