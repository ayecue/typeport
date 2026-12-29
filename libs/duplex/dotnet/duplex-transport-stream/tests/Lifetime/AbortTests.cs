using System.Collections.Concurrent;
using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Typecast.Binary.Envelope;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Lifetime;

public class AbortTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_interrupt_a_stalled_socket_write(bool isDisposed)
    {
        var hub = new Hub();
        var (client, server) = ConnectSockets();
        using var closing = client;
        // Windows otherwise buffers a write of any size and completes it immediately.
        if (OperatingSystem.IsWindows())
            server.SendBufferSize = 0;
        var driver = new StreamConnection(
            hub,
            StreamDriver.CreateFromTcpClient(server, BothRoles),
            new RecordingSecurity { Handshake = new byte[32 * 1024 * 1024] }
        );
        var endCount = 0;
        driver.Transport.OnShutdown += () => endCount++;
        driver.Start();
        hub.RunReadyWork();
        Assert.True(driver.QueuedBytes > 0);
        if (isDisposed)
        {
            driver.Dispose();
            Thread.Sleep(50);
            Assert.True(driver.QueuedBytes > 0);
        }

        driver.Abort();

        Assert.Equal(1, endCount);
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
        Assert.True(SpinWait.SpinUntil(() => driver.QueuedBytes == 0, WaitLimit));
        driver.Abort();
        driver.Dispose();
        hub.RunReadyWork();
        Assert.Equal(1, endCount);
    }

    [Fact]
    public void should_not_await_a_stream_that_blocks()
    {
        var hub = new Hub();
        var stream = new BlockedStream();
        var security = new RecordingSecurity { Handshake = new byte[10] };
        var driver = new StreamConnection(hub, stream, security);
        driver.Start();
        hub.RunReadyWork();
        Assert.True(stream.WriteStart.Wait(WaitLimit, TestContext.Current.CancellationToken));

        driver.Abort();

        Assert.Equal(10, driver.QueuedBytes);
        Assert.True(stream.DisposeStart.Wait(WaitLimit, TestContext.Current.CancellationToken));
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
        stream.WriteRelease.Release();
        stream.DisposeRelease.Set();
        Assert.True(SpinWait.SpinUntil(() => driver.QueuedBytes == 0, WaitLimit));
        Assert.False(stream.WriteStart.Wait(0, TestContext.Current.CancellationToken));
    }

    [Fact]
    public void should_discard_the_posted_records()
    {
        var hub = new Hub();
        var input = LengthEnvelope.Instance.CreateHeader(1).Append((byte)7).ToArray();
        var stream = new SuppliedStream(input);
        var security = new RecordingSecurity();
        var driver = new StreamConnection(hub, stream, security);
        driver.Start();
        Assert.True(SpinWait.SpinUntil(() => stream.ReadBytes == input.Length, WaitLimit));
        Thread.Sleep(50);

        driver.Abort();
        hub.RunReadyWork();

        Assert.Empty(security.Received);
        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }

    [Fact]
    public void should_post_the_disconnect_from_another_thread()
    {
        var hub = new Hub();
        var driver = new StreamConnection(hub, new SuppliedStream([]));
        driver.Start();
        var thread = new Thread(driver.Abort);
        thread.Start();
        Assert.True(thread.Join(WaitLimit));
        Assert.Null(driver.Transport.EndReason);
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
    }

    [Fact]
    public void should_end_in_the_final_action_of_a_manual_hub()
    {
        var hub = new Hub();
        var stream = new SuppliedStream([]);
        var driver = new StreamConnection(hub, stream);
        driver.Start();
        ErrorCode? reason = null;

        var stop = hub.StopAsync(() =>
        {
            driver.Abort();
            reason = driver.Transport.EndReason;
        });

        Assert.True(stop.IsCompletedSuccessfully);
        Assert.Equal(ErrorCode.ConnectionLoss, reason);
        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }

    [Fact]
    public void should_dispose_with_its_hub()
    {
        var stream = new SuppliedStream([]);
        var dedicatedHub = new Hub();
        var thread = dedicatedHub.Start();
        var reasons = new BlockingCollection<ErrorCode?>();
        dedicatedHub.Post(() =>
        {
            var driver = new StreamConnection(dedicatedHub, stream);
            driver.Transport.OnShutdown += () => reasons.Add(driver.Transport.EndReason);
            driver.Start();
            reasons.Add(null);
        });
        Assert.Null(TakeNext(reasons));

        dedicatedHub.Stop();

        Assert.True(thread.Join(WaitLimit));
        Assert.Equal(ErrorCode.ConnectionLoss, TakeNext(reasons));
        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }
}
