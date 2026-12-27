# Typeport.Duplex.Client.Strategy

`ClientSession` accepts only outgoing client notifications. Call `GetSession()` on the hub owner thread after `OnAck`. Without an active connection it throws `ChannelException` with kind `Unavailable`.

After [registering SnapshotStrategy](https://www.nuget.org/packages/Typeport.Duplex.Strategy.Snapshot):

```csharp
using Typeport.Duplex.Strategy;

var session = observer.GetSession();
var options = new SnapshotOptions(limits, maxAge: 1000);
session.Bind<SnapshotStrategy, SnapshotOptions>(Position.MessageType, options);
session.Submit(new Position(7, "moving"));
session.Flush();
```

After disconnect, `Bind` and `Submit` throw, `Invalidate` returns false and `Flush` does nothing.

`netstandard2.1` · [Typeport.Duplex.Client.Strategy.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
