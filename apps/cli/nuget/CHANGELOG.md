# Typeport.Tools

## 0.1.3 · 2026-12-13

A generated Rust protocol module contains only its local peer's send trait: the provider's module no longer has the
client's `<Client>Channel` trait or its impl for `Channel<Client, D, C>`, and the client's module no longer has the
provider's. Both peers' `Peer` impls stay, since a channel accesses the remote peer through `Peer::Remote`.

## 0.1.2 · 2026-12-12

The package has a README, which nuget.org shows on its page.

## 0.1.1 · 2026-12-12

`typeport generate` writes GreyScript: the `greyscript` language (the feature `greyscript` of `typeport-cli`, on by
default) writes a module per schema with the termbase codec, with the encoders and decoders of the unions its options
`encoders` and `decoders` name, a `header`, and `variant_sets` that export the indexes of tagged variants; with the
option `runtime`, a target also writes the termbase runtime module once.
`typecast-termbase-greyscript` writes the GreyScript code and carries the GreyScript termbase runtime,
`GreyScriptCodec::RUNTIME`.

The GitHub release of a version has the reman plugin of typeport, `reman-typeport-worker` for the eight platforms of
`typeport` with its manifest `reman-plugin.json`, which serves reman's `duplex` and `schema` ecosystems, beside the
`typeport` binaries.

## 0.1.0 · 2026-12-12

First release.
