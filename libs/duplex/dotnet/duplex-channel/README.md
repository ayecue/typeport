# Typeport.Duplex.Channel

What the client and provider channels of duplex protocols share in C#: the `DuplexChannel` base with sessions, health
checks and sends, `Router`, `ChannelOptions`, and typed requests and streams (`CallResult`, `IDownload`, `IUpload`,
`IDuplexCall`, `IStreamReader`, `IStreamWriter`, `IResponseWriter`, `IRequestContext`).

Applications reference `Typeport.Duplex.Client` or `Typeport.Duplex.Provider`, which open and accept the connections.
`ProtocolBinding` connects a protocol's descriptors to its generated codecs. An `IPayloadCodec` in
`ChannelOptions.Codec` replaces the binary encoding of payloads. `Typeport.Duplex.Integration` contains the endpoint API
that the role packages use.

Subscribe to `OnClose` immediately after constructing the channel. If the transport disconnected during or after
`Start()`, the hub reports the close on the channel's startup turn. A channel that fails its security check closes
with `Insecure`. If the owner aborted setup before `Start()`, construction throws `ChannelException`.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Channel.Sources` contains the same library as C# sources, for projects that compile it
into their own assembly, such as Unity plugins.
