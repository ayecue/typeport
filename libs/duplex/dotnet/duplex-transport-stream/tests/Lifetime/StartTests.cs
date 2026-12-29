using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Lifetime;

public class StartTests
{
    [Theory]
    [InlineData(DriverRoles.Client)]
    [InlineData(DriverRoles.Provider)]
    [InlineData(BothRoles)]
    public void should_declare_its_contract(DriverRoles roles)
    {
        using var driver = StreamDriver.CreateFromStream(new SuppliedStream([]), roles);

        Assert.Equal("stream", driver.Name);
        Assert.Equal(roles, driver.Roles);
        Assert.Equal(Capabilities.Persistent, driver.Capabilities);
        Assert.Equal(WriteCompletion.Tracked, driver.WriteCompletion);
    }

    [Theory]
    [InlineData(DriverRoles.None)]
    [InlineData((DriverRoles)4)]
    public void should_leave_the_stream_open_if_the_roles_are_invalid(DriverRoles roles)
    {
        using var stream = new SuppliedStream([]);

        Assert.Throws<ArgumentOutOfRangeException>(() =>
            StreamDriver.CreateFromStream(stream, roles)
        );

        Assert.False(stream.IsDisposed);
    }

    [Fact]
    public void should_leave_the_stream_open_if_the_flavour_is_blank()
    {
        using var stream = new SuppliedStream([]);

        Assert.Throws<ArgumentException>(() =>
            StreamDriver.CreateFromStream(stream, BothRoles, " ")
        );

        Assert.False(stream.IsDisposed);
    }

    [Fact]
    public void should_not_read_before_the_start()
    {
        var hub = new Hub();
        var stream = new SuppliedStream(Enclose([1]));
        using var driver = new StreamConnection(hub, stream);
        Thread.Sleep(50);
        Assert.Equal(0, stream.ReadBytes);

        driver.Start();

        Assert.True(SpinWait.SpinUntil(() => stream.ReadBytes == 2, WaitLimit));
    }

    [Fact]
    public void should_refuse_a_second_start_and_keep_the_first_receiver()
    {
        var hub = new Hub();
        var stream = new SuppliedStream([]);
        using var driver = StreamDriver.CreateFromStream(stream, BothRoles);
        var first = new RecordingReceiver(hub);
        var second = new RecordingReceiver(hub);
        driver.Start(first);

        Assert.Throws<InvalidOperationException>(() => driver.Start(second));

        stream.Append(Enclose(new byte[3]));
        RunUntil(hub, () => !first.Events.IsEmpty);
        Assert.Equal(["receive 3"], first.Events);
        Assert.Empty(second.Events);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_a_prepared_stream_that_never_started(bool isHubStopped)
    {
        var hub = new Hub();
        var stream = new SuppliedStream([]);
        var owner = StreamDriver.CreateFromStream(stream, BothRoles).Prepare(hub);

        if (isHubStopped)
            hub.Stop();
        else
            owner.Dispose();

        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }

    [Fact]
    public void should_report_an_end_that_preceded_the_start()
    {
        var hub = new Hub();
        var driver = StreamDriver.CreateFromStream(new SuppliedStream([]), BothRoles);
        var receiver = new RecordingReceiver(hub);
        driver.Dispose();

        driver.Start(receiver);

        RunUntil(hub, () => !receiver.Events.IsEmpty);
        Assert.Equal(["disconnect"], receiver.Events);
    }
}
