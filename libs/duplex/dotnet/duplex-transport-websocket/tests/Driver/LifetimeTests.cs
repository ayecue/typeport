using System.Diagnostics;
using Typeport.Duplex.IO.WebSocket.Tests.Support;

namespace Typeport.Duplex.IO.WebSocket.Tests.Driver;

public class LifetimeTests
{
    [Fact]
    public void should_start_once()
    {
        var setup = DriverSetup.Start();

        Assert.Throws<InvalidOperationException>(() => setup.Driver.Start(setup.Receiver));
    }

    [Fact]
    public void should_refuse_writes_before_the_start()
    {
        var setup = new DriverSetup();

        Assert.Equal(Submission.Fail(ErrorCode.ConnectionLoss), setup.Driver.Submit([1], 1));

        Assert.Empty(setup.Socket.GetSentRecords());
    }

    [Fact]
    public void should_close_without_a_start()
    {
        var setup = new DriverSetup();
        setup.Socket.AddClose();

        setup.Driver.Dispose();

        setup.RunUntil(() => setup.Closer.Completion.IsCompleted);
        Assert.Equal(1, setup.Socket.CloseCount);
        Assert.False(setup.Socket.IsAborted);
        Assert.Throws<InvalidOperationException>(() => setup.Driver.Start(setup.Receiver));
    }

    [Fact]
    public void should_close_after_the_pending_write()
    {
        var setup = DriverSetup.Start();
        var write = new TaskCompletionSource();
        setup.Socket.HandleSend = () => write.Task;
        setup.Driver.Submit([1], 1);

        setup.Driver.Dispose();
        setup.Driver.Dispose();
        setup.Settle();
        Assert.Equal(0, setup.Socket.CloseCount);
        write.SetResult();
        setup.RunUntil(() => setup.Socket.CloseCount == 1);
        setup.Socket.AddClose();

        setup.RunUntil(() => setup.Socket.IsDisposed);
        Assert.False(setup.Socket.IsAborted);
        Assert.Equal([(ErrorCode.ConnectionLoss, null)], setup.Receiver.Ends);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_post_the_end_before_it_releases_the_socket(bool isFailure)
    {
        var setup = DriverSetup.Start();
        if (isFailure)
            setup.Socket.FailReads();
        else
            setup.Socket.AddClose();

        Assert.True(
            SpinWait.SpinUntil(() => setup.Closer.Completion.IsCompleted, DriverSetup.WaitLimit)
        );
        Assert.Empty(setup.Receiver.Ends);

        setup.Hub.RunReadyWork();
        Assert.Single(setup.Receiver.Ends);
    }

    [Fact]
    public void should_abort_a_peer_that_never_responds_to_the_close()
    {
        var setup = DriverSetup.Start();
        var stopwatch = Stopwatch.StartNew();

        setup.Driver.Dispose();
        Assert.True(stopwatch.Elapsed < TimeSpan.FromSeconds(1));

        setup.RunUntil(() => setup.Socket.IsDisposed);
        Assert.True(setup.Socket.IsAborted);
        Assert.True(stopwatch.Elapsed > TimeSpan.FromSeconds(4));
    }

    [Fact]
    public void should_close_when_the_hub_stops()
    {
        var setup = DriverSetup.Start();

        setup.Hub.Stop();
        setup.Socket.AddClose();

        setup.RunUntil(() => setup.Socket.IsDisposed);
        Assert.False(setup.Socket.IsAborted);
    }

    [Fact]
    public void should_return_fresh_random_bytes()
    {
        var driver = new DriverSetup().Driver;

        var bytes = driver.GetRandomBytes();

        Assert.Equal(16, bytes.Length);
        Assert.NotEqual(bytes, driver.GetRandomBytes());
    }
}
