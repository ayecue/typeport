using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Diagnostics.Network.Tests.Support.ReaderSetup;

namespace Typeport.Duplex.Diagnostics.Network.Tests;

public class ReaderTests
{
    [Fact]
    public void should_record_transports_with_the_same_options_separately()
    {
        var hub = new Hub(() => 0);
        var driver = new QueuingDriver();
        var first = driver.CreateTransport(hub, Options);
        var second = new QueuingDriver().CreateTransport(hub, Options);

        driver.Receiver.Receive([1, 2, 3]);

        Assert.Equal(3, Read(first).Counters.BytesReceived);
        Assert.Equal(0, Read(second).Counters.BytesReceived);
    }

    [Fact]
    public void should_report_a_collected_transport_as_detached()
    {
        var (reader, transport) = CreateReaderWithWeakReference();
        for (var pass = 0; pass < 3; pass++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }

        Assert.False(transport.IsAlive);
        var sample = reader.Read();
        Assert.Equal(TransportPhase.Detached, sample.Phase);
        Assert.Equal(1, sample.Counters.RecordsReceived);
        Assert.Null(sample.Gauges);
    }

    [Fact]
    public void should_find_no_reader_without_the_collector()
    {
        var transport = new QueuingDriver().CreateTransport(new Hub(() => 0));

        Assert.False(transport.TryGetMetrics(out _));
    }
}
