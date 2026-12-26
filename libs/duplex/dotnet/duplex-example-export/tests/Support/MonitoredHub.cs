using System.Runtime.CompilerServices;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Example.Export.Tests.Support;

/// <summary>A manual hub whose clock only moves with <see cref="Advance"/>.</summary>
internal sealed class MonitoredHub
{
    private long now;
    private readonly ConditionalWeakTable<Transport, PeerDriver> drivers = new();

    public MonitoredHub() => Hub = new Hub(() => now);

    public static TransportOptions Options { get; } =
        new(
            TransportMetricsCollector.Instance,
            new EventLogCollector(new LogOptions(LogSeverity.Information))
        );

    public Hub Hub { get; }

    public Transport CreateTransport(TransportOptions? options = null)
    {
        var driver = new PeerDriver(Hub);
        var transport = driver.CreateTransport(options ?? Options);
        drivers.Add(transport, driver);
        return transport;
    }

    public IDriverReceiver GetReceiver(Transport transport) =>
        drivers.TryGetValue(transport, out var driver)
            ? driver.Receiver
            : throw new InvalidOperationException();

    /// <summary>Opens a client without monitoring. The session of the returned provider logs one activation.</summary>
    public CalculatorChannel Connect(Transport transport)
    {
        var channel = new CalculatorChannel(
            transport,
            new CalculatorRouter(),
            new ChannelOptions
            {
                WithoutHealthCheck = true,
                Observer = ChannelMetricsCollector.Instance,
            }
        );
        Assert.True(drivers.TryGetValue(transport, out var driver));
        var client = new PeerDriver(Hub) { Peer = driver.Receiver };
        var peer = client.CreateTransport();
        driver.Peer = client.Receiver;
        _ = new UserChannel(
            peer,
            new UserRouter(),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        Hub.RunReadyWork();
        Assert.NotNull(channel.Connection);
        return channel;
    }

    public void Advance(long milliseconds)
    {
        now += milliseconds;
        Hub.RunReadyWork();
    }
}
