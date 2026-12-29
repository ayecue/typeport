# Version histories

Schema and protocol folders record their versions next to the model:

```text
units/
  model.schema        the model you edit
  .history/
    1.data            versions of major 1
    1.notes           generated changelog of major 1
    2.data, 2.notes
```

Generators read definitions from the `.data` files. They read the model only to verify that it is committed.

## Commands

```sh
typeport status units          # show the locked, open and pending versions
typeport commit units          # record the model
typeport lock units            # lock the open version
typeport check units           # verify the model, locked versions, footer and notes
typeport show units/.history/1.data
typeport diff units 1.0 1.1    # list added and removed entries
```

All commands except `diff` accept several paths. Imports are searched next to each folder, or in the folders given with `--root <folder>`.

In this repository, run `cargo run --quiet -p typeport-cli -- <command>`. `make lint-histories` checks every history.

## Workflow

1. Edit the model.
2. Run `typeport commit <folder>`. It compares the model with the newest locked version and creates a minor or a major. New versions require confirmation; `--confirmed` skips it and is required without a terminal.
3. Commit again after further edits. The newest version stays open, and each commit updates it, until you lock it.
4. Run `typeport lock <folder>` for a release. If the version imports open versions, lock those first or pass `--with-imports`.

`lock` validates all folders before writing and locks imports first. A write error can leave earlier folders locked.

Locked versions can't change. `typeport check` and `typeport generate` fail if the model has uncommitted changes.

## Minors and majors

Peers and stored data can use any minor of a major. A change that breaks this requires a new major.

| Minor                                                                         | Major                                                                 |
| ----------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| Append optional or defaulted fields, or mandatory fields with [fills](#fills) | Insert, remove, rename or change fields; append flattened fields      |
| Append union variants and enumeration members                                 | Remove, rename or change variants and members                         |
| Add types, constants and tag declarations                                     | Remove or rename types; change constants                              |
| Change documentation and ordinary tags                                        | Change defaults, requirements, string encodings, encoding revision or `const tag` values |
| Import a newer minor of the same major                                        | Import another major or an older minor                                |

Documentation and ordinary tags don't create a version: `commit` updates the footer. Protocols have [additional rules](protocols.md#versions).

### Fills

A minor can append a mandatory field without a default if a fill supplies its value for older data:

| Fill                              | Value                                                                               |
| --------------------------------- | ----------------------------------------------------------------------------------- |
| `constant <value>`                | A constant                                                                          |
| `copy <field>`                    | Another field of the same struct or variant                                         |
| `map <field> <value>=<value>,...` | A value for each value of a `bool` or enumeration field; every value must be mapped |

`copy` and `map` accept only mandatory fields without a default that the older minor declares. Respond `major` to create a major instead.

### Questions

`commit` asks about changes it can't resolve. Without a terminal, or with `--confirmed`, pass the responses in a file with `--responses <file>`:

```toml
[rename]
World = "Daemon"
"World.port" = "daemon_port"
"World.legacy" = "none"

[up]
"Daemon.owner" = "copy client"
"Level.Verbose" = "Debug"

[down]
conversion = "allow"
"World.legacy" = "constant 0"
```

| Table      | Responses                                                                                                                         |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `[rename]` | The new name of a removed type, field, variant, member or message, or `none`                                                      |
| `[up]`     | `conversion`: `allow`, `manual` or `unavailable`. With `allow`: a fill, `manual field`, or `major` in a minor; variant/member map |
| `[down]`   | `conversion`: `allow`, `manual` or `unavailable`. With `allow`, also the `[up]` questions in reverse                              |

In a major, `[up]` and `[down]` also accept `manual` and `unavailable` for an entire type, or `manual field` for a single field so the remaining fields stay automatic. Setting `conversion = "manual"` or `"unavailable"` on both `[up]` and `[down]`—or passing `--manual` to `typeport commit`—skips the interactive survey and marks all migrations manual. Removed mandatory fields are dropped. If `commit` lists further questions, add their responses and run it again.

A major stores the responses as its migration from the previous major using History Format 4 (field-level manual and unavailable rules are stored as dotted paths). Rust, TypeScript and C# generators automatically convert matching fields, renames, fills, numeric widening and checked narrowing (`i8`–`i64`, `u8`–`u64`, `f32`→`f64`), optional/nullable presence transitions, union payload changes (`Unit`, `Value`, `Fields`), and local `flatten` fields. They generate methods to implement for `manual` types and `manual field` hooks, and return a migration error for `unavailable` conversions. See [`migrations`](generation.md#typeporttoml).

## History file format (version 4)

`M.data` contains the header `TDH`, the format byte `4`, the major, the length-prefixed records and a length-prefixed footer. Readers reject other formats. Format 4 is frozen: a byte-level change requires a new format number and a converter. The [golden files](../libs/typedef/rs/typedef-schema-history/tests) cover the format.

- **Records:** each contains a minor, flags, an encoding revision, a hash, entries and an optional migration. New majors use [revision 1](generation.md#binary-encoding-revisions). `M.0` contains all items. Later minors contain additions, changed settings and updated import versions. Field order, variant indices and member values are explicit.
- **Hash:** FNV-1a over the previous record's hash, the encoding revision, the entries and the migration. The lock flag is excluded.
- **Footer:** documentation, ordinary tags, version statuses, declaration order and an FNV-1a hash of the model with LF line endings. Record hashes exclude it. Only the footer of the newest major is updated.
- **String types:** code 2 is UTF-8 and code 9 is UTF-16LE. Tools that support only code 2 can't load definitions that contain code 9.

`check` reports missing, stale and orphaned notes. `commit` regenerates missing and stale ones. Delete orphaned notes after confirming that their `.data` file was removed intentionally.

To show `.data` files as text in `git diff`, add `**/.history/*.data binary diff=typeport-history` to `.gitattributes` and configure the driver:

```sh
git config diff.typeport-history.textconv "typeport show"
```
