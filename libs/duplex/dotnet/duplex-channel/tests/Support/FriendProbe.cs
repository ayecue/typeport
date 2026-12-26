using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.Internal.Scheduler;

namespace Typeport.Duplex.Tests;

/// <summary>Compiles to references for <see cref="CoreInternalsTests"/>, which never runs it.</summary>
internal static class FriendProbe<T>
{
    public static T Read(SegmentReader reader, PayloadType type) => reader.Read<T>(type);

    public static EndpointRoute.DeliveryTarget CreateTarget(
        EndpointRoute route,
        MessageType type,
        StrategyBinding binding
    ) => new(route, type, binding);

    public static bool Run(HubRunner runner) => runner.RunReadyWork();

    public static Hub CreateHub(Func<long> clock) => new(clock, clock);
}
