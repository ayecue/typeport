using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class CapacityRequestSetup
{
    private protected const long FullQueue = 1 << 24;

    private protected readonly Hub hub = new(() => 0);
    private protected readonly ControlledDriver driver = new() { QueuedBytes = FullQueue };
    private protected readonly Transport transport;

    private protected CapacityRequestSetup() =>
        transport = new Transport(hub, driver, options: MonitorSetup.Options);

    private protected void ScheduleWrites(string name, int count, List<string> turns)
    {
        CapacityWait? wait = null;
        wait = transport.Writer.CreateEndpointWait(
            () =>
            {
                while (count > 0)
                {
                    if (!transport.Writer.HasCapacity(wait!))
                    {
                        wait!.Schedule();
                        return;
                    }
                    count--;
                    turns.Add(name);
                    transport.Writer.AcceptBuilder();
                }
            },
            () => count > 0
        );
        wait.Schedule();
    }

    private protected void AssertRequests(long count, bool isWaiting)
    {
        Assert.True(transport.TryGetMetrics(out var reader));
        var metrics = reader.Read();
        Assert.Equal(count, metrics.Counters.CapacityRequests);
        Assert.Equal(isWaiting, metrics.Gauges!.Value.IsWaitingForCapacity);
    }
}
