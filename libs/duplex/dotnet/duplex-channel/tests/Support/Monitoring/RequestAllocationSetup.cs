using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Support;

internal static class RequestAllocationSetup
{
    internal const int Samples = 21;
    internal const int RequestsPerSample = 48;

    internal static Peers Connect(TransportOptions? monitoring, IChannelObserverFactory? observer)
    {
        var handlers = new Handlers();
        handlers.Events.EnsureCapacity(2 * Samples * RequestsPerSample);
        var peers = new Peers(
            new Hub(() => 0, () => 0),
            handlers,
            monitoring: monitoring,
            observer: observer
        );
        peers.Connect();
        // Frame descriptions allocate strings independently of the protocol and its counters.
        peers.Caller.RecordsFrames = peers.Receiver.RecordsFrames = false;
        return peers;
    }

    internal static long MeasureAllocation(Peers peers, int count)
    {
        var start = GC.GetAllocatedBytesForCurrentThread();
        for (var index = 0; index < count; index++)
        {
            var result = peers.UserChannel.AddAsync(new Add(2, 3), CancellationToken.None);
            peers.Hub.RunReadyWork();
            Assert.True(result.IsCompletedSuccessfully);
        }
        return GC.GetAllocatedBytesForCurrentThread() - start;
    }
}
