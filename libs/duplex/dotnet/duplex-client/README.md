# Typeport.Duplex.Client

Open one connection per generated `ClientChannel`. Add a [client driver](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#packages) and use the same version of `Typeport.Duplex.Core` as Client.

The channel queues notifications until `OnAck`. Either peer can initiate unary or streaming calls. For a declared handshake, read `Ack` or `Denial` on the generated channel.

Refusal, timeout or closure ends the channel permanently. Check `VersionRefusal` for version conflicts and create a new channel to reconnect.

`netstandard2.1` · [Typeport.Duplex.Client.Sources](https://www.nuget.org/packages/Typeport.Duplex.Client.Sources)
