using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests.Monitoring;

public class PressureTests : QueuedBytesSetup
{
    [Theory]
    [InlineData(false, false, false)]
    [MemberData(nameof(MonitorSetup.GetSelections), MemberType = typeof(MonitorSetup))]
    public void should_resume_only_unexpired_snapshots(
        bool hasMetrics,
        bool hasChannelMetrics,
        bool hasLog
    )
    {
        var driver = new QueuingDriver();
        var options = new TransportOptions(
            hasMetrics ? TransportMetricsCollector.Instance : null,
            hasLog ? new EventLogCollector(new LogOptions(LogSeverity.Information, 1)) : null
        );
        var channel = ConnectTracker(
            driver,
            options: options,
            observer: hasChannelMetrics ? ChannelMetricsCollector.Instance : null
        );
        driver.ReadFrames();
        var transport = driver.Transport!;
        var limits = new SnapshotLimits(3, 240, 80);
        var strategy = transport.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100, 40)
        );
        Assert.Equal(hasMetrics, transport.TryGetMetrics(out var metrics));
        Assert.Equal(hasChannelMetrics, channel.TryGetMetrics(out var counts));
        Assert.Equal(hasLog, transport.TryTakeLogReader(out var log));

        channel.SubmitDelivery(CreateStatus(1, 1));
        now = 10;
        var fresh = CreateStatus(2, 2);
        channel.SubmitDelivery(fresh);
        driver.QueuedBytes = MaxBufferedBytes;
        now = 99;
        hub.RunReadyWork();
        Assert.Equal(2, strategy.GetStats().PendingKeys);
        if (metrics != null)
            Assert.Equal(
                strategy.GetStats().PendingBytes,
                metrics.Read().Gauges!.Value.StrategyBytes
            );
        var error = Assert.Throws<ChannelException>(() => channel.Send(new Location(0, 0, 3)));
        Assert.Equal(ErrorCode.Overload, error.Code);

        now = 100;
        hub.RunReadyWork();
        Assert.Equal(1, strategy.GetStats().Expired);
        Assert.Equal(1, strategy.GetStats().PendingKeys);
        Assert.Empty(driver.SentBatches);
        driver.QueuedBytes = 0;
        driver.Receiver.ResumeWrites();
        hub.RunReadyWork();
        Assert.Equal([DescribeStatus(fresh)], driver.ReadFrames());
        Assert.Equal(1, strategy.GetStats().Committed);
        Assert.Equal(0, strategy.GetStats().PendingBytes);
        if (metrics != null)
            Assert.Equal(0, metrics.Read().Gauges!.Value.StrategyBytes);
        if (counts != null)
            Assert.Equal(1, counts.Read().Counters.OverloadReturns);

        now = 200;
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
        transport.Disconnect();
        if (log != null)
        {
            Assert.True(log.LostEvents > 0);
            Assert.Equal(1, log.Read(new LogEvent[2]));
        }
    }
}
