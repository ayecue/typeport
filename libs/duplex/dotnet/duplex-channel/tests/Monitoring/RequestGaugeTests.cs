using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Tests.Support;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class RequestGaugeTests : RequestGaugeSetup
{
    [Fact]
    public void should_report_both_directions_and_keep_them_after_the_end()
    {
        var peers = CreatePeers();
        peers.Connect();
        handlers.OnAdd = _ => new(new TaskCompletionSource<long>().Task);
        _ = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        hub.RunReadyWork();
        peers.Receiver.Remote = null;
        _ = peers.Calculator.ConfirmAsync(new("continue?"), Token);

        AssertRequests(peers.UserChannel, outbound: 1, inbound: 0);
        AssertRequests(peers.Calculator, outbound: 1, inbound: 1);
        peers.Receiver.Transport.Disconnect();

        Assert.Equal(ChannelPhase.Ended, MonitorSetup.ReadDetailed(peers.Calculator).Phase);
        AssertRequests(peers.Calculator, outbound: 1, inbound: 1);
    }

    [Fact]
    public async Task should_report_a_stream_only_while_it_waits_for_credit()
    {
        var release = new TaskCompletionSource();
        handlers.OnSum = async reader =>
        {
            await release.Task.ConfigureAwait(false);
            while (await reader.ReadAsync().ConfigureAwait(false) is { HasValue: true }) { }
            return 0;
        };
        var peers = CreatePeers(new() { WithoutHealthCheck = true, StreamWindow = 1 });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        await sum.Writer.WriteAsync(1);
        Assert.Equal(0, ReadWaiting(peers));

        var blocked = sum.Writer.WriteAsync(2).AsTask();

        Assert.Equal(1, ReadWaiting(peers));
        Assert.True(peers.UserChannel.TryGetMetrics(out var reader));
        Assert.Null(reader.Read().Gauges!.Value.WaitingForCredit);
        release.SetResult();
        peers.PumpUntil(() => blocked.IsCompleted);
        Assert.Equal(0, ReadWaiting(peers));
        await blocked;
    }

    [Fact]
    public void should_not_report_a_stream_that_waits_for_capacity_or_the_connection()
    {
        var peers = CreatePeers();
        using var early = peers.UserChannel.Sum(new Sum(), Token);
        Assert.False(early.Writer.WriteAsync(1).IsCompleted);
        Assert.Equal(0, ReadWaiting(peers));
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        peers.Caller.QueuedBytes = FullQueue;

        Assert.False(sum.Writer.WriteAsync(1).IsCompleted);

        Assert.Equal(0, ReadWaiting(peers));
        Assert.True(peers.Caller.Transport.TryGetMetrics(out var metrics));
        Assert.True(metrics.Read().Gauges!.Value.IsWaitingForCapacity);
    }

    [Fact]
    public void should_report_messages_queued_before_the_connection()
    {
        var peers = CreatePeers();
        peers.UserChannel.Send(new Log("early"));
        _ = peers.UserChannel.AddAsync(new Add(1, 2), Token);

        var queued = MonitorSetup.ReadDetailed(peers.UserChannel).Gauges!.Value;
        Assert.Equal(OpeningState.Opening, queued.OpeningState);
        Assert.Equal(2, queued.PreconnectionMessages);
        Assert.Equal(1, queued.OutboundRequests);
        peers.Connect();

        var active = MonitorSetup.ReadDetailed(peers.UserChannel).Gauges!.Value;
        Assert.Equal(OpeningState.Active, active.OpeningState);
        Assert.Equal(0, active.PreconnectionMessages);
        Assert.Equal(0, active.OutboundRequests);
    }

    [Fact]
    public void should_release_expired_requests_without_an_overload()
    {
        handlers.OnSum = _ => new(new TaskCompletionSource<long>().Task);
        var peers = CreatePeers();
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        hub.RunReadyWork();
        AssertRequests(peers.UserChannel, outbound: 1, inbound: 0);

        now += 1000;
        hub.RunReadyWork();

        Assert.True(sum.Result.IsFaulted);
        AssertRequests(peers.UserChannel, outbound: 0, inbound: 0);
        AssertRequests(peers.Calculator, outbound: 0, inbound: 0);
        Assert.Equal(0, MonitorSetup.ReadDetailed(peers.UserChannel).Counters.OverloadReturns);
        Assert.Equal(0, MonitorSetup.ReadDetailed(peers.Calculator).Counters.OverloadReturns);
    }
}
