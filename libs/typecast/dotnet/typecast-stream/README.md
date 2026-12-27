# Typeport.Typecast.Stream

Pass incoming bytes to `RecordStream.Process` with `LengthEnvelope` for binary records or `NewlineEnvelope` for JSON. The callback receives complete records. After processing the final input, check `UnreadBytes` for an incomplete record. Use `ChunkAssembler` when the sender splits one record into chunks.

Target: `netstandard2.1`. [Framing and quotas](https://github.com/ayecue/typeport/blob/main/docs/codecs.md#streams-of-records) · [Source package](https://www.nuget.org/packages/Typeport.Typecast.Stream.Sources)
