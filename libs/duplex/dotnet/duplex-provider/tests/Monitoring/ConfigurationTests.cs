using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.MetricSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class ConfigurationTests
{
    [Theory]
    [MemberData(nameof(MonitorSetup.GetSelections), MemberType = typeof(MonitorSetup))]
    public void should_enable_each_collector_independently(
        bool hasMetrics,
        bool hasChannelMetrics,
        bool hasLog
    )
    {
        var provider = Create(hasMetrics, hasChannelMetrics, hasLog);

        Assert.Equal(hasMetrics, provider.Transport.TryGetMetrics(out _));
        Assert.Equal(hasChannelMetrics, provider.Channel.TryGetMetrics(out _));
        Assert.Equal(hasLog, provider.Log != null);
        Assert.Equal(hasMetrics || hasLog, provider.Transport.Monitor != null);
    }

    [Fact]
    public void should_stay_off_without_options()
    {
        var provider = Create(false, false, false);

        Assert.False(provider.Transport.TryGetMetrics(out _));
        Assert.False(provider.Channel.TryGetMetrics(out _));
        Assert.Null(provider.Log);
        Assert.Null(provider.Transport.Monitor);
    }

    [Theory]
    [MemberData(nameof(GetScenarios), MemberType = typeof(MetricSetup))]
    public void should_exchange_the_same_frames(
        string name,
        bool hasMetrics,
        bool hasChannelMetrics,
        bool hasLog
    )
    {
        var run = () =>
            Scenario.Run(
                name,
                monitoring: MonitorSetup.CreateOptions(hasMetrics, hasLog),
                observer: hasChannelMetrics ? ChannelMetricsCollector.Instance : null
            );

        Assert.Null(Record.Exception(run));
    }

    [Theory]
    [MemberData(nameof(MonitorSetup.GetSelections), MemberType = typeof(MonitorSetup))]
    public void should_allocate_nothing_more_per_message(
        bool hasMetrics,
        bool hasChannelMetrics,
        bool hasLog
    )
    {
        const int messageCount = 2000;
        var plain = Create(false, false, false);
        var monitored = Create(hasMetrics, hasChannelMetrics, hasLog);
        plain.Open();
        monitored.Open();
        var expected = long.MaxValue;
        var actual = long.MaxValue;
        // The runtime can recompile methods during a round, which changes what they allocate.
        for (var round = 0; round < 5; round++)
        {
            expected = Math.Min(expected, MeasureAllocation(plain, messageCount));
            actual = Math.Min(actual, MeasureAllocation(monitored, messageCount));
        }

        // No object fits into a byte per message.
        Assert.True(actual - expected < messageCount, $"{actual} bytes instead of {expected}");
    }
}
