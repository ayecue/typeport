# Change files

```sh
reman change rs/typedef-schema:minor ts/@typeport/typedef-core:patch -m "Describe the user-visible change."
```

In `pending/*.md`, list affected projects in YAML front matter. Use `rs/<crate>`, `ts/<package>`, `dotnet/<package>` or `duplex/<definition folder>`. Set each level to `major`, `minor`, `patch` or `none`. Use `none` when the entry needs no version bump.

Write the change and any migration step below the front matter. [Release preparation](../docs/releasing.md) copies that text into the package changelogs and archives the entry by date.
