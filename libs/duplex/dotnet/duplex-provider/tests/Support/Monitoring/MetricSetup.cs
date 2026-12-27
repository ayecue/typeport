using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal static class MetricSetup
{
    internal const long FullQueue = 16 << 20;
    internal const int FallbackMilliseconds = 10;

    internal static HandshakeState ReadState(DuplexChannel channel) =>
        MonitorSetup.ReadDetailed(channel).Gauges!.Value.HandshakeState;

    public static TheoryData<string, bool, bool, bool> GetScenarios()
    {
        var cases = new TheoryData<string, bool, bool, bool>();
        foreach (var name in ScenarioManifest.Unsecured)
        {
            for (var mask = 1; mask < 8; mask++)
                cases.Add(name, (mask & 1) != 0, (mask & 2) != 0, (mask & 4) != 0);
        }
        return cases;
    }

    internal static MonitoredProvider Create(
        bool hasMetrics,
        bool hasChannelMetrics,
        bool hasLog
    ) => new(MonitorSetup.CreateOptions(hasMetrics, hasLog), hasChannelMetrics: hasChannelMetrics);

    internal static long MeasureAllocation(MonitoredProvider provider, int count)
    {
        var batch = ProviderSetup.EncodeLog();
        var update = FixtureSetup.CreateProgress(new("update"));
        provider.Driver.SentBatches.Clear();
        provider.Driver.SentBatches.EnsureCapacity(count);
        var start = GC.GetAllocatedBytesForCurrentThread();
        for (var index = 0; index < count; index++)
        {
            provider.Transport.Receive(batch);
            provider.Channel.Send(update);
            provider.Hub.RunReadyWork();
        }
        return GC.GetAllocatedBytesForCurrentThread() - start;
    }
}
