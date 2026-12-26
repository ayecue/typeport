using System.Collections.Concurrent;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Network;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Monitoring;

internal static class MetricsSetup
{
    internal static TransportCounters ReadMetrics(Hub hub, Transport transport)
    {
        var samples = new BlockingCollection<TransportCounters>();
        hub.Post(() =>
        {
            Assert.True(transport.TryGetMetrics(out var reader));
            samples.Add(reader.Read().Counters);
        });
        return TakeNext(samples);
    }
}
