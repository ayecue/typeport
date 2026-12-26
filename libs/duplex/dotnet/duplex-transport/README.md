# Typeport.Duplex.Transport

Runs the connections of duplex channels in C#. `Hub` schedules all work of a thread. `Transport` routes the batches of
one connection to its channels, limits queued output and submits records to an `IDriver`.

```csharp
var owner = Transport.Prepare(hub, driver);
// Attach channels to owner.Transport.
owner.Start();
```

`Prepare` takes ownership of the driver, and nothing is read before `Start`. Call both on the hub's owner. Dispose the
`PreparedTransport` there to end the connection, also if attaching a channel throws.

Applications normally reference a role package, such as `Typeport.Duplex.Client`, and one of its drivers. Reference this
package to write a driver (`IDriver`, `IDriverReceiver`, `Submission`) or transport security (`ITransportSecurity`,
`IBatchOverhead`). [Custom
drivers](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#custom-drivers) describes the
contract and the optional interfaces. `Typeport.Duplex.Integration` contains what the channel, role and monitoring
packages use.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Transport.Sources` contains the same library as C# sources, for projects that compile it
into their own assembly, such as Unity plugins.
