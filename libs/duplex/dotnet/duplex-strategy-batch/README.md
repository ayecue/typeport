# Typeport.Duplex.Strategy.Batch

`BatchStrategy` groups channels into [batches](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#batching-and-completion) and divides the byte budget among them. `Typeport.Duplex.Transport` uses it by default and handles fragmentation.

`netstandard2.1` · [Typeport.Duplex.Strategy.Batch.Sources](https://www.nuget.org/packages/Typeport.Duplex.Strategy.Batch.Sources)
