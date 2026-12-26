using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

/// <summary>A calculator provider on a manual hub whose clock only moves with <see cref="Advance"/>.</summary>
internal sealed class MonitoredProvider
{
    private long now;

    public MonitoredProvider(
        TransportOptions? options,
        ChannelOptions? channelOptions = null,
        bool hasChannelMetrics = true,
        IDriver? driver = null,
        ITransportSecurity? security = null
    )
    {
        Hub = TransportSetup.CreateHub(() => now);
        Driver = driver as QueuingDriver ?? new QueuingDriver();
        Transport = new Transport(Hub, driver ?? Driver, security, options);
        channelOptions ??= new ChannelOptions { WithoutHealthCheck = true };
        channelOptions.Observer = hasChannelMetrics ? ChannelMetricsCollector.Instance : null;
        Channel = new CalculatorChannel(Transport, Router, channelOptions);
        Transport.TryTakeLogReader(out var log);
        Log = log;
        Hub.RunReadyWork();
    }

    public static TransportOptions Metrics { get; } = new(TransportMetricsCollector.Instance);

    public static TransportOptions CreateLogOptions(
        LogSeverity minimum = LogSeverity.Information,
        int capacity = LogOptions.DefaultCapacity
    ) => new(events: new EventLogCollector(new LogOptions(minimum, capacity)));

    public Hub Hub { get; }

    public QueuingDriver Driver { get; }

    public Transport Transport { get; }

    public CallbackRouter Router { get; } = new();

    public CalculatorChannel Channel { get; }

    public LogReader? Log { get; }

    public void Open()
    {
        Receive(FixtureSetup.CreateOpenBatch());
        Assert.NotNull(Channel.Connection);
    }

    public void Receive(byte[] batch)
    {
        Transport.Receive(batch);
        Hub.RunReadyWork();
    }

    public void Advance(long milliseconds)
    {
        now += milliseconds;
        Hub.RunReadyWork();
    }

    public TransportMetrics ReadTransport()
    {
        Assert.True(Transport.TryGetMetrics(out var reader));
        return reader.Read();
    }

    public ChannelMetrics ReadChannel()
    {
        Assert.True(Channel.TryGetMetrics(out var reader));
        return reader.Read();
    }

    public LogEvent[] ReadLog()
    {
        var entries = new LogEvent[LogOptions.MaxCapacity];
        return entries[..Log!.Read(entries)];
    }
}
