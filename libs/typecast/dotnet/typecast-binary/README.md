# Typeport.Typecast.Binary

Use `Codecs="binary"` on a `TypeportSchema` item to generate C# readers and writers. Set `BinaryReader.Minor` to the writer's minor and `Validates` to `true` to check field constraints. Call `VerifyEnd()` after decoding the final value to reject trailing bytes.

Target: `netstandard2.1`. [Binary format](https://github.com/ayecue/typeport/blob/main/docs/codecs.md#binary) · [Source package](https://www.nuget.org/packages/Typeport.Typecast.Binary.Sources)
