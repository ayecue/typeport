namespace Typeport.Duplex.Tests.Pressure;

public class CapacityRetryTests
{
    [Fact]
    public void should_preserve_the_new_session_retry()
    {
        var fixture = new CapacityRetrySetup();
        var events = new List<string>();
        Action? onClock = null;
        var clock = new Hub(() =>
        {
            var callback = onClock;
            onClock = null;
            callback?.Invoke();
            return fixture.now;
        });
        var retry = CapacityRetrySetup.CreateRetry(clock);
        onClock = () =>
        {
            retry.Cancel();
            retry.Schedule(() => events.Add("new"));
        };
        retry.Schedule(() => events.Add("old"));
        fixture.now = 10;
        clock.RunReadyWork();
        Assert.Equal(["new"], events);
        Assert.False(retry.IsScheduled());
    }

    [Fact]
    public void should_release_the_retry_slot_before_the_first_action_runs()
    {
        var fixture = new CapacityRetrySetup();
        var retry = CapacityRetrySetup.CreateRetry(fixture.hub);
        var results = new List<int>();
        retry.Schedule(() =>
        {
            results.Add(1);
            retry.Schedule(() => results.Add(3));
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        });
        retry.Schedule(() => results.Add(2));
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.Equal([1], results);
        fixture.now = 20;
        fixture.hub.RunReadyWork();
        Assert.Equal([1, 3], results);
        Assert.False(retry.IsScheduled());
    }
}
