using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.Diagnostics.Network;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Monitoring.MetricsSetup;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Monitoring;

public class ServerOptionsTests
{
    [Fact]
    public void should_monitor_each_accepted_connection_separately()
    {
        var hub = new Hub();
        var thread = hub.Start();
        var transports = new BlockingCollection<Transport>();
        using var server = new TcpServer(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            transports.Add,
            options: new TransportOptions(TransportMetricsCollector.Instance)
        );
        server.Start();
        using var first = new TcpClient();
        first.Connect(server.Endpoint);
        var firstTransport = TakeNext(transports);
        using var second = new TcpClient();
        second.Connect(server.Endpoint);
        var secondTransport = TakeNext(transports);

        WriteBatch(first.GetStream(), [1, 2, 3]);

        Assert.True(
            SpinWait.SpinUntil(
                () => ReadMetrics(hub, firstTransport).RecordsReceived == 1,
                WaitLimit
            )
        );
        Assert.Equal(3, ReadMetrics(hub, firstTransport).BytesReceived);
        Assert.Equal(0, ReadMetrics(hub, secondTransport).RecordsReceived);
        hub.Stop();
        Assert.True(thread.Join(WaitLimit));
    }
}
