# Version histories

Every schema and protocol folder records its versions next to its model:

```text
units/
  model.schema        the model, the only file to edit
  .history/
    1.data            the versions of major 1, in history format 4
    1.notes           what each version of major 1 adds, changes or removes, generated from 1.data
    2.data, 2.notes   the next major, once there is one
```

Generators read only the `.data` files: they build the definition of the selected major's newest minor, with its
imports, from the committed records. The model is read only to check that the history records it.

## Commands

The `typeport` command (the [`typeport-cli`](../apps/cli) crate) takes schema and protocol folders alike:

```sh
typeport status units          # the version the model describes and whether the history records it
typeport commit units          # records the model: rewrites the open version, or creates one after a confirmation
typeport lock units            # locks the open version
typeport check units ...       # checks the model, locked versions, footer and generated notes
typeport show units/.history/1.data
typeport diff units 1.0 1.1    # the entries added and removed between two versions
```

Imports resolve in the parent folder of each folder unless `--root <folder>` names the folders to look in. In this
repository, `cargo run --quiet -p typeport-cli -- <command>` runs it, and `make lint-histories` checks every history
folder.

## Workflow

1. Edit `model.schema` or `model.protocol`.
2. `typeport commit <folder>` compares the model with the newest locked version: only additions make a new minor, any
   other change a new major, with the reason, such as "changes or removes `Point.x`". It confirms before it creates a
   version (`--confirmed` skips that) and queries what it can't decide (see [Questions](#questions)).
3. Until it is locked, the newest version is open: each commit rewrites it. Open versions are normal between releases.
4. A release locks the open version of each definition it releases, and of the schemas they import:
   `typeport lock --with-imports <folder>`. `lock` fails while a version records an import at an open version, unless
   `--with-imports` locks that one too. The command validates every requested folder and the imports it
   will lock before writing, then locks dependencies first. A write failure can still leave earlier files updated.

A locked version can't change: its hash covers its entries and the hash of the version before it in its major.
`typeport check` and `typeport generate` report an edited but uncommitted model with the folder and the exact
`typeport commit <folder>` command to run.

`deprecated 1.0 "note";` and `unsupported 1.0;` in a protocol model declare the status of a version (see
[protocols.md](protocols.md#versions)).

## Minors and majors

A minor is append-only, so data written at any of a major's minors stays readable by the others. Every other change
of the layout requires a new major:

| A minor may | Only a major may |
|---|---|
| Append optional or defaulted fields, or mandatory fields with fills | Add mandatory fields without fills, or insert fields elsewhere |
| Append enumeration members and union variants | Change or remove fields, variants, members or member values |
| Add types and constants; change docs, ordinary tags and constant values | Rename types, fields, variants or members; change field defaults or the values of `const tag`s |
| Import a newer minor of the same major of a schema | Import another major or an older minor |

`string` and `string<utf8>` share the same history type code and fingerprint. Switching to or from
`string<utf16le>` changes the binary layout, including inside collection types, and requires a new major.
An encoding change alone allows automatic conversion: migration decodes the old representation and writes the
same text in the target encoding.

Every item records the minor that introduced it. Binary layouts are positional, but the JSON codec writes fields,
variants and members by name, so a minor can't rename them. Protocols add rules of their own for messages, peers and
handshakes ([protocols.md](protocols.md#versions)).

### Fills

A minor may append a mandatory field without a default when its `[up]` response fills the values that older minors wrote:

- `constant <value>`;
- `copy <field>`, a mandatory field without a default that the older minor declares in the same struct or variant;
- `map <field> <value>=<value>,...`, which maps every value of such an enumeration or `bool` field.

The response `major` makes the change a major instead. The minor records its fills; binary readers apply them when the
field's minor block is absent, JSON readers when its key is.

### Questions

`commit` queries only what it can't decide, and fails without a terminal unless `--responses <file>` covers it:

- `[rename]`: for each removed type, field, variant, member or message with added items of its kind beside it, which
  one it became, or `none`. JSON readers also accept a renamed field's previous name as its key.
- `[up]`: for a minor's added mandatory fields without defaults, a fill or `major`; for a new major, the same fills,
  `manual` or `unavailable`, and for each removed member or variant, the item it converts to, `manual` or
  `unavailable`. A removed mandatory field is dropped.
- `[down]`: `conversion = "allow"`, `"manual"` or `"unavailable"`; with `allow`, the same questions the other way.

```toml
[rename]
World = "Daemon"
"World.port" = "daemon_port"

[up]
"Daemon.owner" = "copy client"
"Level.Verbose" = "Debug"

[down]
conversion = "allow"
"World.legacy" = "constant 0"
```

A new major records these responses as its migration from the previous major. The generated migrations convert values
between the two majors: they pair types, fields, variants and members by name or rename, convert automatically what
pairs up or has a rule, and generate one method per remaining type to write by hand (Rust and TypeScript today).

## History file format (version 4)

`M.data` is a `TDH` header followed by length-delimited regions: one record per version of major `M`, then a footer.
The format number is the byte after the `TDH` header; 4 is the first released format, and readers reject any other
number. Format 4 is frozen: a byte-level change needs a format 5 reader and writer and a converter, and the golden
files of [`typedef-schema-history`](../libs/typedef/rs/typedef-schema-history/tests) cover the header, model and patch
records, major and minor migrations, every literal kind, footers, statuses, model hashes and encoding revisions.

- **Records:** each has its minor, its form (the model for `M.0`, a patch for later minors), lock and migration flags, a
  reserved encoding revision (always 0), a hash, typed entries and an optional migration. `M.0`'s entries list every
  item of the major; a later minor's the items it adds, the settings it changes and the imports it records at a newer
  version. Entries store field order, variant indices and member values explicitly, so no generator derives them from
  positions. String types use code 2 for UTF-8 and 9 for UTF-16LE, followed by the same minimum, maximum
  and pattern. The attribute array format is unchanged. Tools that only understand code 2 cannot load a definition
  containing code 9.
- **Hashes:** a record's FNV-1a hash covers its encoding revision and body and the previous record's hash; the flags are
  outside it, so locking changes no hash.
- **Footer:** the newest major's footer records documentation, ordinary tag declarations and values, the version
  statuses, the declaration order, and an FNV-1a hash of the model source after normalizing CRLF to LF. It is outside the
  record hashes, so editing documentation or ordinary tags only makes `check` request a `commit`, which rewrites the
  footer without a new version. Older majors' footers are empty and frozen.
- **Notes:** `M.notes` lists what each version adds (`+`), changes or removes, and its migration. It is generated; the
  `.data` file is the record. `typeport check` reports missing, stale or orphaned notes. Run `typeport commit`
  to regenerate missing or stale notes. Remove orphaned notes after confirming their data file was intentionally deleted.

`typeport show <file>` prints the records and the footer as text. With the repository's `.gitattributes`
(`**/.history/*.data binary diff=typeport-history`), `git diff` prints them too once the driver is configured:

```sh
git config diff.typeport-history.textconv "typeport show"
# or, inside this repository:
git config diff.typeport-history.textconv "cargo run --quiet -p typeport-cli -- show"
```
