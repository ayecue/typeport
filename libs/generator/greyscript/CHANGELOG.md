# typeport-generator-greyscript

## 0.1.1 · 2026-12-12

`typeport generate` writes GreyScript: the `greyscript` language (the feature `greyscript` of `typeport-cli`, on by
default) writes a module per schema with the termbase codec, with the encoders and decoders of the unions its options
`encoders` and `decoders` name, a `header`, and `variant_sets` that export the indexes of tagged variants; with the
option `runtime`, a target also writes the termbase runtime module once.
`typecast-termbase-greyscript` writes the GreyScript code and carries the GreyScript termbase runtime,
`GreyScriptCodec::RUNTIME`.
