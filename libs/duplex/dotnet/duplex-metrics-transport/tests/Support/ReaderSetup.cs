using System.Runtime.CompilerServices;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Diagnostics.Network.Tests.Support;

internal static class ReaderSetup
{
    internal static readonly TransportOptions Options = new(TransportMetricsCollector.Instance);

    internal static TransportMetrics Read(Transport transport)
    {
        Assert.True(transport.TryGetMetrics(out var reader));
        return reader.Read();
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static (
        TransportMetricsReader Reader,
        WeakReference Transport
    ) CreateReaderWithWeakReference()
    {
        var driver = new QueuingDriver();
        var transport = driver.CreateTransport(new Hub(() => 0), Options);
        driver.Receiver.Receive([1]);
        Assert.True(transport.TryGetMetrics(out var reader));
        return (reader, new WeakReference(transport));
    }
}
