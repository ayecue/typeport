# Typeport.Duplex.Channel

Client and provider channels inherit session management, health checks and [typed calls and streams](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#typed-exchanges-streams-cancellation-and-reasons) from `DuplexChannel`. Set `ChannelOptions.Codec` to an `IPayloadCodec` to replace binary payload encoding.

Subscribe to `OnClose` immediately after construction to catch startup failures. Insufficient transport security closes the channel with `Insecure`. If the owner aborted setup before `Start()`, construction throws `ChannelException`.

`netstandard2.1` · [Typeport.Duplex.Channel.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
