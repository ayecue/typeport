using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Output;

public class NotificationTests
{
    [Fact]
    public void should_notify_once_after_a_write()
    {
        var hub = new Hub(() => 0);
        var receiver = new RecordingReceiver(hub);
        using var stream = new BlockedStream();
        stream.DisposeRelease.Set();
        using var driver = StreamDriver.CreateFromStream(stream, BothRoles);
        var notifications = (IWriteNotification)driver;
        driver.Start(receiver);
        Assert.False(notifications.TryRequestNotification());
        Assert.Equal(SubmissionKind.Pending, driver.Submit(new byte[10], 1).Kind);
        Assert.True(stream.WriteStart.Wait(WaitLimit, TestContext.Current.CancellationToken));
        Assert.True(notifications.TryRequestNotification());
        Assert.True(notifications.TryRequestNotification());
        Assert.False(hub.RunReadyWork());

        stream.WriteRelease.Release();

        RunUntil(hub, () => receiver.Events.Count == 2);
        Assert.False(hub.RunReadyWork());
        Assert.Equal(["complete 1", "resume"], receiver.Events);
        Assert.Equal(0, driver.QueuedBytes);
    }

    [Fact]
    public void should_promise_a_notification_until_the_completion_has_run()
    {
        var hub = new Hub(() => 0);
        var receiver = new RecordingReceiver(hub);
        using var stream = new SuppliedStream([]);
        using var driver = StreamDriver.CreateFromStream(stream, BothRoles);
        driver.Start(receiver);
        driver.Submit([1], 1);
        Assert.True(SpinWait.SpinUntil(() => driver.QueuedBytes == 0, WaitLimit));

        Assert.True(((IWriteNotification)driver).TryRequestNotification());

        RunUntil(hub, () => receiver.Events.Count == 2);
        Assert.Equal(["complete 1", "resume"], receiver.Events);
        Assert.False(((IWriteNotification)driver).TryRequestNotification());
    }

    [Fact]
    public async Task should_resume_a_blocked_channel_without_a_timer()
    {
        var cancellation = TestContext.Current.CancellationToken;
        // The clock never advances, so a retry timer could not fire.
        var hub = new Hub(() => 0);
        // Its own thread sleeps between the hundreds of writes. A polling test would compete with them for the processor.
        hub.Start();
        var (client, server) = ConnectSockets();
        using var closing = client;
        var acknowledgment = CreateSignal<bool>();
        var overload = CreateSignal<Exception?>();
        var shutdown = CreateSignal<bool>();
        StreamConnection? driver = null;
        CalculatorChannel? channel = null;
        hub.Post(() =>
        {
            driver = new StreamConnection(hub, StreamDriver.CreateFromTcpClient(server, BothRoles));
            channel = new CalculatorChannel(
                driver.Transport,
                new FixtureSetup.Logger([]),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            channel.OnAck += _ => acknowledgment.TrySetResult(true);
            driver.Transport.OnShutdown += () => shutdown.TrySetResult(true);
            driver.Start();
        });
        client.GetStream().Write(Enclose(FixtureSetup.CreateOpenBatch()));
        await acknowledgment.Task.WaitAsync(WaitLimit, cancellation);
        void SendUntilOverload()
        {
            for (; ; )
                channel!.Send(CreateLargeProgress());
        }
        hub.Post(() =>
        {
            var failure = Record.Exception((Action)SendUntilOverload);
            channel!.Close();
            hub.Post(() => overload.SetResult(failure));
        });
        Assert.IsType<ChannelException>(await overload.Task.WaitAsync(WaitLimit, cancellation));
        Assert.False(shutdown.Task.IsCompleted);

        var reading = client.GetStream().CopyToAsync(System.IO.Stream.Null, cancellation);

        await shutdown.Task.WaitAsync(WaitLimit, cancellation);
        await hub.StopAsync(driver!.Dispose).WaitAsync(WaitLimit, cancellation);
        await reading.WaitAsync(WaitLimit, cancellation);
    }
}
