using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests.Scheduling;

public class LifetimeTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_close_only_registered_resources_during_reentry(bool hasFinal)
    {
        var hub = new Hub();
        var closed = new List<string>();
        var second = new HubShutdownRegistration(hub, () => closed.Add("second"));
        var third = new HubShutdownRegistration(hub, () => closed.Add("third"));
        var first = new HubShutdownRegistration(
            hub,
            () =>
            {
                closed.Add("first");
                second.Unregister();
                Assert.True(second.IsClosed);
                Assert.False(second.TryRegister());
                hub.Stop();
            }
        );
        Assert.True(third.TryRegister());
        third.Unregister();
        Assert.True(first.TryRegister());
        Assert.True(first.TryRegister());
        Assert.True(second.TryRegister());
        Assert.True(third.TryRegister());

        if (hasFinal)
            await hub.StopAsync(() => Assert.False(first.IsClosed));
        else
        {
            hub.Stop();
            Assert.False(first.IsClosed);
            hub.RunReadyWork();
        }

        Assert.Equal(["first", "third"], closed);
        Assert.True(first.IsClosed);
        Assert.False(first.TryRegister());
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public async Task should_close_siblings_before_awaited_posts_even_after_a_failure()
    {
        var hub = new Hub();
        var order = new List<string>();
        var failure = new ApplicationException();
        var first = new HubShutdownRegistration(
            hub,
            () =>
            {
                order.Add("first");
                Assert.True(HubScheduling.PostCleanup(hub, () => order.Add("cleanup")));
                throw failure;
            }
        );
        var second = new HubShutdownRegistration(hub, () => order.Add("second"));
        Assert.True(first.TryRegister());
        Assert.True(second.TryRegister());
        Assert.True(HubScheduling.TryPost(hub, () => order.Add("discarded")));
        Assert.True(HubScheduling.TryPost(hub, () => order.Add("awaited"), isAwaited: true));

        var error = await Assert.ThrowsAsync<ApplicationException>(() =>
            hub.StopAsync(() => order.Add("final"))
        );

        Assert.Same(failure, error);
        Assert.Equal(["final", "first", "second", "awaited", "cleanup"], order);
    }

    [Fact]
    public async Task should_reject_a_nested_pump_during_manual_shutdown()
    {
        var hub = new Hub();
        var ran = false;
        var registration = new HubShutdownRegistration(
            hub,
            () => Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork())
        );
        Assert.True(registration.TryRegister());
        Assert.True(hub.Post(() => ran = true));

        await hub.StopAsync(() => { });

        Assert.False(ran);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_process_a_stop_queued_by_the_clock_before_waiting()
    {
        var reads = 0;
        Hub hub = null!;
        hub = new Hub(() =>
        {
            // The first read finds no ready timer. The second determines how long to wait.
            if (++reads == 2)
                hub.Stop();
            return 0;
        });
        var thread = hub.Start();
        try
        {
            Assert.True(thread.Join(TimeSpan.FromSeconds(5)));
        }
        finally
        {
            hub.Post(() => { });
        }
    }
}
