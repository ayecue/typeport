# Change files

Add a change file to `pending/` with `reman change` for each package change that belongs in the release notes:

```sh
reman change rs/typedef-schema:minor ts/@typeport/typedef-core:patch -m "What changed, for the users of the packages."
```

```md
---
rs/typedef-schema: minor
ts/@typeport/typedef-core: patch
---

What changed, for the users of the packages.
```

The front matter names each package the change affects, by language and name (`rs/<crate>`, `ts/<package>`,
`dotnet/<package>`, `duplex/<definition folder>`), with the level of the change: `major`, `minor`, `patch`, or `none` for
a change that needs no release.

`reman release prepare` adds the changes to each package's change log and moves the change files into a folder named
for the release date. `release.toml` records every package's version at the last release.
