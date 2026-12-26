using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.Support.RequestAllocationSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class RequestAllocationTests
{
    [Theory]
    [MemberData(nameof(MonitorSetup.GetSelections), MemberType = typeof(MonitorSetup))]
    public void should_preserve_steady_state_request_allocations(
        bool hasMetrics,
        bool hasChannelMetrics,
        bool hasLog
    )
    {
        var plain = Connect(null, null);
        var monitored = Connect(
            MonitorSetup.CreateOptions(hasMetrics, hasLog),
            hasChannelMetrics ? ChannelMetricsCollector.Instance : null
        );
        MeasureAllocation(plain, Samples * RequestsPerSample);
        MeasureAllocation(monitored, Samples * RequestsPerSample);

        // Isolated allocations can occur on either thread sample, even with tiering disabled.
        // A per-request cost changes every pair of batches.
        var differences = new long[Samples];
        for (var round = 0; round < Samples; round++)
        {
            var before = MeasureAllocation(plain, RequestsPerSample / 2);
            var sample = MeasureAllocation(monitored, RequestsPerSample);
            differences[round] = sample - before - MeasureAllocation(plain, RequestsPerSample / 2);
        }

        Array.Sort(differences);
        Assert.Equal(0, differences[Samples / 2]);
    }
}
