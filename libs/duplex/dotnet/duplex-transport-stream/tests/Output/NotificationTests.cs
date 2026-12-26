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
        var notifications = (IWriteNotifications)driver;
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

        Assert.True(((IWriteNotifications)driver).TryRequestNotification());

        RunUntil(hub, () => receiver.Events.Count == 2);
        Assert.Equal(["complete 1", "resume"], receiver.Events);
        Assert.False(((IWriteNotifications)driver).TryRequestNotification());
    }

    [Fact]
    public void should_resume_a_blocked_channel_without_a_timer()
    {
        // The clock never advances, so a retry timer could not fire.
        var hub = new Hub(() => 0);
        var (client, server) = ConnectSockets();
        using var closing = client;
        using var driver = new StreamConnection(
            hub,
            StreamDriver.CreateFromTcpClient(server, BothRoles)
        );
        var channel = new CalculatorChannel(
            driver.Transport,
            new FixtureSetup.Logger([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        var hasShutDown = false;
        driver.Transport.OnShutdown += () => hasShutDown = true;
        driver.Start();
        client.GetStream().Write(Enclose(FixtureSetup.CreateOpenBatch()));
        RunUntil(hub, () => channel.Connection != null);
        void SendUntilOverload()
        {
            for (; ; )
                channel.Send(CreateLargeProgress());
        }
        Assert.Throws<ChannelException>((Action)SendUntilOverload);
        channel.Close();
        hub.RunReadyWork();
        Assert.False(hasShutDown);

        var reader = new Thread(() =>
        {
            var buffer = new byte[64 * 1024];
            while (client.GetStream().Read(buffer) > 0) { }
        });
        reader.Start();

        RunUntil(hub, () => hasShutDown);
        driver.Dispose();
        Assert.True(reader.Join(WaitLimit));
    }
}
