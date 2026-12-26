# Typeport.Duplex.Strategy

Contracts for the output of duplex transports in C#. A custom delivery strategy implements
`IDeliveryStrategy<TOptions>`: it decides which pending value of a key to replace and when to send it, while the
transport retains the bytes. Register it with `Transport.RegisterStrategy`. `Typeport.Duplex.Strategy.Snapshot` is a
complete implementation, and the [strategy
contract](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#strategy-contract) lists the rules.

In `Offer`, call `offer.Store(commit)` to insert a frame or `offer.Store(commit, previous)` to replace a
pending handle for the same binding and key. Update your index, deadline and readiness in `commit(handle)`.
Transport calls it synchronously after `Offer` returns and the final capacity check succeeds. If `Offer`
throws or Transport refuses the frame, the callback never runs and the previous handle stays valid.

The package also contains the contracts of the ordered planner (`IOrderedPlanner`) and of the role policies
(`ISendPolicy`, `IDeliverySender`). It references no other package.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Strategy.Sources` contains the same library as C# sources, for projects that compile it
into their own assembly, such as Unity plugins.
