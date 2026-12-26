# Typeport.Duplex.Provider.Strategy.Batch

The policy for ordered and prompt messages of a Typeport Duplex provider. `ProviderChannel` creates its
`ProviderBatchPolicy`; an application needs no reference to this package.

The policy leaves the declared limit of each message to the client that receives it. It also decides whether a message
queued before the connection was accepted is sent unchanged, encoded for an earlier minor version or refused.

A message that the transport refuses throws `Overload` and isn't kept. .NET sends all ordered messages of a transport in
one bundle.

It targets `netstandard2.1`. Of Core it uses only the protocol definitions, never a channel or a transport.

`Typeport.Duplex.Provider.Strategy.Batch.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
