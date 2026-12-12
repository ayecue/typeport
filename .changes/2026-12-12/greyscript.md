---
rs/typecast-termbase-greyscript: patch
rs/typeport-generator-greyscript: patch
rs/typeport-cli: patch
ts/@typeport/cli: patch
dotnet/Typeport.Tools: patch
---

`typeport generate` writes GreyScript: the `greyscript` language (the feature `greyscript` of `typeport-cli`, on by
default) writes a module per schema with the termbase codec, with the encoders and decoders of the unions its options
`encoders` and `decoders` name, a `header`, and `variant_sets` that export the indexes of tagged variants.
`typecast-termbase-greyscript` writes the GreyScript code and carries the GreyScript termbase runtime,
`GreyScriptCodec::RUNTIME`.
