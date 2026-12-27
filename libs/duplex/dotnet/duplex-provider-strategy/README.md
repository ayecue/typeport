# Typeport.Duplex.Provider.Strategy

Get a new `ProviderSession` on the hub owner thread for each accepted connection. While listening, `GetSession()` throws `ChannelException` with kind `Unavailable`.

Bind outgoing provider notifications after [registering SnapshotStrategy](https://www.nuget.org/packages/Typeport.Duplex.Strategy.Snapshot):

```csharp
using Typeport.Duplex.Strategy;

var session = tracker.GetSession();
var options = new SnapshotOptions(limits, maxAge: 1000);
session.Bind<SnapshotStrategy, SnapshotOptions>(Status.MessageType, options);
session.Submit(new Status("ready", 7));
session.Flush();
```

On an expired session, `Bind` and `Submit` throw, `Invalidate` returns false and `Flush` does nothing.

`netstandard2.1` · [Typeport.Duplex.Provider.Strategy.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
