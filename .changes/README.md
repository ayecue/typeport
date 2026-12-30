# Change files

```sh
reman change rs/typedef-schema:minor ts/@typeport/typedef-core:patch -m "Describe the user-visible change."
```

In `pending/*.md`, list affected projects in YAML front matter. Use `rs/<crate>`, `ts/<package>`, `dotnet/<package>` or `duplex/<definition folder>`. Set each level to `major`, `minor`, `patch` or `none`. Use `none` when the entry needs no version bump.

Below the front matter, write a title of at most 100 characters, a blank line, then details and any migration step. [Release preparation](../docs/releasing.md) copies the text into the changelogs of the named packages, lists the title in those of dependent packages and archives the entry by date.
