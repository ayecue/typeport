using Typeport.Duplex.Diagnostics.Channel.Tests.Support;

namespace Typeport.Duplex.Diagnostics.Channel.Tests;

public class RecorderTests
{
    [Fact]
    public void should_count_the_same_rejection_once_across_channels()
    {
        var setup = new RecorderSetup();
        var sibling = new RecorderSetup();
        var rejection = new object();

        setup.Observer.RecordOverload(rejection);
        setup.Observer.RecordOverload(rejection);
        sibling.Observer.RecordOverload(rejection);

        Assert.Equal(1, setup.Reader.Read().Counters.OverloadReturns);
        Assert.Equal(0, sibling.Reader.Read().Counters.OverloadReturns);
    }

    [Fact]
    public void should_count_equal_rejections_separately()
    {
        var setup = new RecorderSetup();
        setup.Observer.RecordOverload(new EqualRejection());
        setup.Observer.RecordOverload(new EqualRejection());

        Assert.Equal(2, setup.Reader.Read().Counters.OverloadReturns);
    }

    [Fact]
    public void should_count_a_rejection_once_when_hubs_observe_it_concurrently()
    {
        var setups = Enumerable.Range(0, 8).Select(_ => new RecorderSetup()).ToArray();
        for (var round = 0; round < 200; round++)
        {
            var rejection = new object();
            Parallel.ForEach(setups, target => target.Observer.RecordOverload(rejection));
        }

        // The setups belong to the thread of the test.
        Assert.Equal(200, setups.Sum(target => target.Reader.Read().Counters.OverloadReturns));
    }

    [Fact]
    public void should_reset_the_health_with_each_session()
    {
        var setup = new RecorderSetup();
        setup.Observer.RecordSessionStart();
        setup.Observer.RecordHealth(Health.Unhealthy);
        Assert.Equal(Health.Unhealthy, setup.Reader.Read().Gauges!.Value.Health);

        setup.Observer.RecordSessionEnd();

        Assert.Equal(Health.Healthy, setup.Reader.Read().Gauges!.Value.Health);
    }

    [Theory]
    [InlineData(ErrorCode.Overload, true, 1)]
    [InlineData(ErrorCode.Overload, false, 0)]
    [InlineData(ErrorCode.Timeout, true, 0)]
    public void should_count_only_a_local_close_for_overload(
        ErrorCode reason,
        bool isLocal,
        long expected
    )
    {
        var setup = new RecorderSetup();
        setup.Observer.BeginClose(reason, isLocal, setup.ReadGauges(true));
        setup.Observer.RecordSessionEnd();
        Assert.Equal(ChannelPhase.EndTransition, setup.Reader.Read().Phase);

        setup.Observer.FinishClose();

        var final = setup.Reader.Read();
        Assert.Equal(ChannelPhase.End, final.Phase);
        Assert.Equal(reason, final.CloseReason);
        Assert.Equal(expected, final.Counters.OverloadCloses);
        Assert.Equal(1, final.Counters.SessionsEnded);
        Assert.Equal(4, final.Gauges!.Value.AwaitingCredit);
    }

    [Fact]
    public void should_scan_requests_only_for_a_detailed_read()
    {
        var setup = new RecorderSetup();
        Assert.Null(setup.Reader.Read().Gauges!.Value.AwaitingCredit);
        Assert.Equal(4, setup.Reader.ReadDetailed().Gauges!.Value.AwaitingCredit);
    }

    [Fact]
    public void should_track_session_and_invalid_notification_counters_without_saturation()
    {
        var setup = new RecorderSetup();
        setup.Observer.RecordSessionStart();
        setup.Observer.RecordInvalidNotification();
        setup.Observer.RecordSessionEnd();

        var counters = setup.Reader.Read().Counters;
        Assert.Equal(1, counters.SessionsStarted);
        Assert.Equal(1, counters.SessionsEnded);
        Assert.Equal(1, counters.InvalidNotifications);
        Assert.False(counters.IsSaturated);
    }

    [Fact]
    public void should_distinguish_hub_ownership_and_reject_off_thread_reads()
    {
        var setup = new RecorderSetup();
        var otherHub = new Hub();
        Assert.False(setup.Reader.BelongsTo(otherHub));
        Exception? offThreadError = null;
        var thread = new Thread(() =>
        {
            try
            {
                _ = setup.Reader.Read();
            }
            catch (Exception error)
            {
                offThreadError = error;
            }
        });
        thread.Start();
        thread.Join();
        Assert.IsType<InvalidOperationException>(offThreadError);
    }
}
