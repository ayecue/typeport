using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DeliveryDeadlineTests : QueuedBytesSetup
{
    [Fact]
    public void should_preserve_an_immediate_update_during_driver_submission()
    {
        var driver = new QueuingDriver();
        var tracker = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        driver.Transport!.RegisterStrategy(
            new SnapshotStrategy(
                limits,
                update =>
                    Proposal.Insert(
                        update.Now + (update.Key == 1 ? 5 : 0),
                        update.Now + update.MaxAge
                    )
            )
        );
        tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        var first = CreateStatus(1, 1);
        var second = CreateStatus(2, 2);
        driver.OnSend = () => Assert.Equal(DeliveryStatus.Stored, tracker.SubmitDelivery(second));
        tracker.SubmitDelivery(first);
        now = 5;
        hub.RunReadyWork();
        Assert.Equal([DescribeStatus(first), DescribeStatus(second)], driver.ReadFrames());
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    public void should_preserve_delivery_deadlines_while_waiting_for_notification(
        bool expire,
        bool withWriter
    )
    {
        var driver = new ControlledDriver();
        var transport = new Transport(hub, driver);
        var tracker = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        if (withWriter)
            ProviderSetup.CreateChannel(transport, []);
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        if (withWriter)
            transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        var limits = new SnapshotLimits(3, 240, 80);
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100, 40)
        );
        tracker.SubmitDelivery(CreateStatus(1, 1));
        driver.QueuedBytes = MaxBufferedBytes;
        now = 40;
        Assert.True(hub.RunReadyWork());
        if (withWriter)
        {
            transport.Receive(ProviderSetup.EncodeRequest(7));
            hub.RunReadyWork();
        }
        now = 99;
        Assert.False(hub.RunReadyWork());
        Assert.Equal(1, driver.NotificationRequests);
        Assert.Empty(driver.SentBatches);
        if (expire)
        {
            now = 100;
            Assert.True(hub.RunReadyWork());
            Assert.Equal(1, snapshots.GetStats().Expired);
        }
        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        hub.RunReadyWork();
        Assert.Equal(expire ? 0 : 1, snapshots.GetStats().Committed);
        Assert.Equal(0, snapshots.GetStats().PendingBytes);
        Assert.Equal(1, driver.NotificationRequests);
        var reader = new TestFrames.Reader();
        var frames = driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(batch => batch.Frames)
            .ToList();
        if (expire)
            Assert.Empty(frames);
        else
            Assert.Contains(DescribeStatus(CreateStatus(1, 1)), frames);
        if (withWriter)
            Assert.Single(frames, frame => frame.StartsWith("Failure(id 7,"));
        now = 200;
        Assert.False(hub.RunReadyWork());
    }
}
