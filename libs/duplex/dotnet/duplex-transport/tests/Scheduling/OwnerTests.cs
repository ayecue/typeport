using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.OtherThread;

namespace Typeport.Duplex.Tests.Scheduling;

public class OwnerTests
{
    [Fact]
    public void should_reject_other_threads_before_running_work()
    {
        var hub = new Hub();
        var count = 0;
        hub.Post(() => count++);
        var transport = new Transport(hub, new MemoryDriver());

        Assert.IsType<InvalidOperationException>(RunElsewhere(() => hub.RunReadyWork()));
        Assert.IsType<InvalidOperationException>(
            RunElsewhere(() => new Transport(hub, new MemoryDriver()))
        );
        Assert.IsType<InvalidOperationException>(RunElsewhere(transport.Disconnect));
        Assert.IsType<InvalidOperationException>(RunElsewhere(transport.ResumeWrites));
        Assert.IsType<InvalidOperationException>(RunElsewhere(() => transport.Receive([])));
        Assert.Equal(0, count);
        Assert.Null(transport.EndReason);
    }

    [Fact]
    public void should_reject_a_nested_turn_and_remain_usable()
    {
        var hub = new Hub();
        hub.Post(() => hub.RunReadyWork(1, TimeSpan.FromSeconds(1)));
        Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork());
        var count = 0;
        hub.Post(() => count++);
        Assert.True(hub.RunReadyWork());
        Assert.Equal(1, count);
    }

    [Fact]
    public void should_allow_a_dedicated_owner_after_a_failed_transport()
    {
        var hub = new Hub();
        var security = new RecordSecurity
        {
            OnCreate = () =>
            {
                Assert.Throws<InvalidOperationException>(() => hub.Start());
                throw new ApplicationException();
            },
        };
        Assert.Throws<ApplicationException>(() => new Transport(hub, new MemoryDriver(), security));
        var thread = hub.Start();
        hub.Stop();
        Assert.True(thread.Join(TimeSpan.FromSeconds(5)));
    }

    [Fact]
    public void should_preserve_ownership_of_a_nested_transport()
    {
        var hub = new Hub();
        var security = new RecordSecurity
        {
            OnCreate = () =>
            {
                _ = new Transport(hub, new MemoryDriver());
                throw new ApplicationException();
            },
        };
        Assert.Throws<ApplicationException>(() => new Transport(hub, new MemoryDriver(), security));
        Assert.Throws<InvalidOperationException>(() => hub.Start());
    }

    [Fact]
    public void should_select_a_dedicated_owner_only_before_use()
    {
        var hub = new Hub();
        _ = new Transport(hub, new MemoryDriver());
        Assert.Throws<InvalidOperationException>(() => hub.Start());

        var dedicatedHub = new Hub();
        dedicatedHub.Start();
        Assert.False(dedicatedHub.IsCurrent);
        Assert.Throws<InvalidOperationException>(() => dedicatedHub.RunReadyWork());
        Assert.Throws<InvalidOperationException>(() => dedicatedHub.Start());
        dedicatedHub.Stop();
    }
}
