using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Hooks.Provider;
using static Typeport.Duplex.Tests.MetricSetup;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class ChannelMetricsTests
{
    [Fact]
    public void should_keep_the_counts_across_sessions()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        // A repeated Open only repeats the response.
        provider.Receive(FixtureSetup.CreateOpenBatch());
        provider.Receive(EncodeClose());

        var listening = provider.ReadChannel();
        Assert.Equal(ChannelPhase.Active, listening.Phase);
        Assert.Equal(HandshakeState.Idle, listening.Gauges!.Value.HandshakeState);
        Assert.Equal(1, listening.Counters.SessionsStarted);
        Assert.Equal(1, listening.Counters.SessionsEnded);

        provider.Open();

        var active = provider.ReadChannel();
        Assert.Equal(HandshakeState.Success, active.Gauges!.Value.HandshakeState);
        Assert.Equal(2, active.Counters.SessionsStarted);
        Assert.Equal(1, active.Counters.SessionsEnded);
    }

    [Fact]
    public void should_keep_the_gauges_from_before_the_close()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Channel.Send(FixtureSetup.CreateProgress(new("first")));
        provider.Channel.Send(FixtureSetup.CreateProgress(new("second")));

        provider.Channel.Close(ErrorCode.Overload);

        var final = provider.ReadChannel();
        Assert.Equal(ChannelPhase.End, final.Phase);
        Assert.Equal(ErrorCode.Overload, final.CloseReason);
        Assert.Equal(2, final.Gauges!.Value.PreconnectionMessages);
        Assert.Equal(1, final.Counters.OverloadCloses);
        Assert.Equal(0, final.Counters.SessionsEnded);
        Assert.Equal(TransportPhase.Active, provider.ReadTransport().Phase);
    }

    [Fact]
    public void should_report_a_close_that_waits_for_output_as_ending()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        provider.Driver.QueuedBytes = FullQueue;

        provider.Channel.Close();
        Assert.Equal(ChannelPhase.EndTransition, provider.ReadChannel().Phase);
        provider.Driver.QueuedBytes = 0;
        provider.Advance(10);

        var final = provider.ReadChannel();
        Assert.Equal(ChannelPhase.End, final.Phase);
        Assert.Equal(HandshakeState.Success, final.Gauges!.Value.HandshakeState);
        Assert.Equal(1, final.Counters.SessionsEnded);
    }

    [Fact]
    public void should_finish_a_waiting_close_with_the_transport()
    {
        var provider = new MonitoredProvider(MonitorSetup.Options);
        provider.Open();
        provider.Driver.QueuedBytes = FullQueue;
        provider.Channel.Close(ErrorCode.Denial);

        provider.Transport.Disconnect();

        var final = provider.ReadChannel();
        Assert.Equal(ChannelPhase.End, final.Phase);
        Assert.Equal(ErrorCode.Denial, final.CloseReason);
        Assert.Equal(1, final.Counters.SessionsEnded);
        Assert.Single(provider.ReadLog(), entry => entry.Kind == LogEventKind.ChannelClosure);
    }

    [Fact]
    public void should_count_a_nested_overload_once()
    {
        var codec = new CallbackCodec();
        var provider = new MonitoredProvider(
            MonitoredProvider.Metrics,
            new ChannelOptions { WithoutHealthCheck = true, Codec = codec }
        );
        provider.Open();
        var update = FixtureSetup.CreateProgress(new("update"));
        codec.OnEncode = () =>
        {
            provider.Driver.QueuedBytes = FullQueue;
            provider.Channel.Send(update);
        };

        Assert.Throws<ChannelException>(() => provider.Channel.Send(update));
        Assert.Equal(1, provider.ReadChannel().Counters.OverloadReturns);

        Assert.Throws<ChannelException>(() => provider.Channel.Send(update));
        Assert.Equal(2, provider.ReadChannel().Counters.OverloadReturns);
    }

    [Fact]
    public void should_not_count_a_send_on_a_closed_channel_as_an_overload()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Channel.Close();

        Assert.Throws<ChannelException>(() =>
            provider.Channel.Send(FixtureSetup.CreateProgress(new("update")))
        );

        Assert.Equal(0, provider.ReadChannel().Counters.OverloadReturns);
    }

    [Fact]
    public void should_report_the_health_of_the_current_session()
    {
        var provider = new MonitoredProvider(
            MonitorSetup.Options,
            new ChannelOptions { HealthCheck = new HealthCheck(10, 1, 3) }
        );
        provider.Open();
        // The first check still finds the activity of no message.
        for (var check = 0; check < 2; check++)
            provider.Advance(10);
        Assert.Equal(Health.Unhealthy, provider.ReadChannel().Gauges!.Value.Health);

        provider.Receive(EncodeLog());

        Assert.Equal(Health.Healthy, provider.ReadChannel().Gauges!.Value.Health);
        Assert.Equal(
            [
                LogEventKind.SessionActivation,
                LogEventKind.HealthDegradation,
                LogEventKind.HealthRecovery,
            ],
            provider.ReadLog().Select(entry => entry.Kind)
        );
    }

    [Fact]
    public void should_reset_the_health_with_the_session()
    {
        var provider = new MonitoredProvider(
            MonitorSetup.Options,
            new ChannelOptions { HealthCheck = new HealthCheck(10, 1, 2) }
        );
        provider.Open();
        for (var check = 0; check < 3; check++)
            provider.Advance(10);
        Assert.Equal(Health.Healthy, provider.ReadChannel().Gauges!.Value.Health);
        Assert.Equal(1, provider.ReadChannel().Counters.SessionsEnded);

        provider.Open();

        var entries = provider.ReadLog();
        Assert.Equal(ErrorCode.Timeout, entries[^2].Reason);
        Assert.Equal(LogEventKind.SessionActivation, entries[^1].Kind);
        Assert.Equal(2, entries[^1].Session);
        Assert.DoesNotContain(entries, entry => entry.Kind == LogEventKind.HealthRecovery);
    }

    [Fact]
    public void should_count_an_overload_that_crosses_channels_once()
    {
        var codec = new CallbackCodec();
        var outer = new MonitoredProvider(
            null,
            new ChannelOptions { WithoutHealthCheck = true, Codec = codec }
        );
        var inner = new MonitoredProvider(null);
        outer.Open();
        inner.Open();
        inner.Driver.QueuedBytes = FullQueue;
        var update = FixtureSetup.CreateProgress(new("update"));
        codec.OnEncode = () => inner.Channel.Send(update);

        Assert.Throws<ChannelException>(() => outer.Channel.Send(update));

        Assert.Equal(1, inner.ReadChannel().Counters.OverloadReturns);
        Assert.Equal(0, outer.ReadChannel().Counters.OverloadReturns);
    }

    [Fact]
    public void should_collect_a_single_channel_among_siblings()
    {
        var provider = new MonitoredProvider(null);
        var sibling = new InstallerChannel(
            provider.Transport,
            new InstallerRouter(),
            new ChannelOptions { WithoutHealthCheck = true }
        );

        provider.Open();

        Assert.Equal(1, provider.ReadChannel().Counters.SessionsStarted);
        Assert.False(sibling.TryGetMetrics(out _));
        Assert.Null(provider.Transport.Monitor);
    }
}
