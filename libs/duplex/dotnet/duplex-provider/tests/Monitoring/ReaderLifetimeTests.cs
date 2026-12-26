using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.ReaderSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class ReaderLifetimeTests
{
    [Fact]
    public void should_not_retain_the_transport_or_the_channel()
    {
        var readers = CreateReaders();

        Collect();

        Assert.False(readers.Target.IsAlive);
        Assert.False(readers.Router.IsAlive);
        var transport = readers.Transport.Read();
        Assert.Equal(TransportPhase.Detached, transport.Phase);
        Assert.Equal(1, transport.Counters.RecordsReceived);
        Assert.Null(transport.Gauges);
        Assert.Null(transport.EndReason);
        var channel = readers.Channel.Read();
        Assert.Equal(ChannelPhase.Detached, channel.Phase);
        Assert.Equal(1, channel.Counters.SessionsStarted);
        Assert.Null(channel.CloseReason);
        Assert.Equal(1, readers.Log.UnreadCount);
        Assert.Null(readers.Log.EndReason);
    }

    [Fact]
    public void should_reuse_readers_and_publish_the_complete_terminal_values()
    {
        var provider = new MonitoredProvider(MonitorSetup.Options);
        provider.Open();
        Assert.True(provider.Transport.TryGetMetrics(out var transport));
        Assert.True(provider.Channel.TryGetMetrics(out var channel));
        var active = channel.Read();
        provider.Transport.Disconnect(FailureCategory.Read);
        Assert.True(provider.Transport.TryGetMetrics(out var sameTransport));
        Assert.True(provider.Channel.TryGetMetrics(out var sameChannel));
        Assert.Same(transport, sameTransport);
        Assert.Same(channel, sameChannel);
        var ended = transport.Read();
        var closed = channel.Read();
        Assert.Equal(ChannelPhase.Active, active.Phase);
        Assert.Equal(0, active.Counters.SessionsEnded);
        Assert.Equal(TransportPhase.Ended, ended.Phase);
        Assert.Equal(FailureCategory.Read, ended.Failure);
        Assert.Equal(ChannelPhase.Ended, closed.Phase);
        Assert.Equal(1, closed.Counters.SessionsEnded);
        Assert.Null(
            RecordOnThread(() =>
            {
                Assert.Equal(ended, transport.Read());
                Assert.Equal(closed, channel.Read());
                Assert.Equal(closed, channel.ReadDetailed());
            })
        );
    }

    [Fact]
    public void should_require_the_owner_until_the_end()
    {
        var provider = new MonitoredProvider(MonitorSetup.Options);
        Assert.True(provider.Transport.TryGetMetrics(out var metrics));
        Assert.True(provider.Channel.TryGetMetrics(out var channel));

        Assert.IsType<InvalidOperationException>(RecordOnThread(() => metrics.Read()));
        Assert.IsType<InvalidOperationException>(RecordOnThread(() => channel.Read()));
        Assert.IsType<InvalidOperationException>(
            RecordOnThread(() => provider.Log!.Read(new LogEvent[1]))
        );
        provider.Transport.Disconnect();

        Assert.Null(RecordOnThread(() => metrics.Read()));
        Assert.Null(RecordOnThread(() => channel.Read()));
        Assert.Null(RecordOnThread(() => provider.Log!.Read(new LogEvent[1])));
    }
}
