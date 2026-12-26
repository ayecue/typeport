using static Typeport.Duplex.IO.Worker.Tests.PortSetup;

namespace Typeport.Duplex.IO.Worker.Tests;

public sealed class PortTests
{
    [Fact]
    public void should_freeze_distinct_roles_and_transfer_each_port_only_once()
    {
        var left = new Receiver();
        var right = new Receiver();
        Assert.Throws<ArgumentOutOfRangeException>(() => WorkerPort.CreatePair(0));
        Assert.Throws<ArgumentOutOfRangeException>(() => new WorkerAttachment(DriverRoles.None));
        var (first, second) = WorkerPort.CreatePair();
        Assert.Throws<ArgumentException>(() => first.Bind(left.Hub, Client, Client));
        using var sender = first.Bind(left.Hub, Client, Provider);
        first.Dispose();
        Assert.Throws<InvalidOperationException>(() => first.Bind(right.Hub, Client));
        Assert.Throws<InvalidOperationException>(() => second.Bind(left.Hub, Provider));
        using var peer = second.Bind(right.Hub, Provider);
        Assert.Equal(DriverRoles.Client | DriverRoles.Provider, sender.Roles);
        Assert.Equal(DriverRoles.Provider, peer.Roles);
        Assert.Equal("port", sender.Name);
        Assert.Equal(WriteCompletion.Tracked, sender.WriteCompletion);
        Assert.Equal(Capabilities.Persistent, sender.Capabilities);
        Assert.Equal(16, sender.GetRandomBytes().Length);
        Assert.Throws<InvalidOperationException>(() => sender.Start(right));
        sender.Start(left);
        Assert.Throws<InvalidOperationException>(() => sender.Start(left));
        peer.Start(right);
    }

    [Fact]
    public void should_hold_one_record_until_peer_start_and_receipt_even_without_channels()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair(3);
        using var sender = first.Bind(left.Hub, Provider);
        var queue = Assert.IsAssignableFrom<IQueuingDriver>(sender);
        var capacity = Assert.IsAssignableFrom<IRecordCapacity>(sender);
        var notifications = Assert.IsAssignableFrom<IWriteNotifications>(sender);
        sender.Start(left);
        Assert.Equal(SubmissionKind.Pending, sender.Submit([1, 2, 3], 41).Kind);
        Assert.Equal(ErrorCode.Overload, sender.Submit([4], 42).Reason);
        Assert.Equal(3, queue.QueuedBytes);
        Assert.Equal(0, capacity.RecordCapacity.Available);
        Assert.True(notifications.TryRequestNotification());
        Assert.True(notifications.TryRequestNotification());
        using var peer = second.Bind(right.Hub, Client);
        right.Hub.RunReadyWork();
        Assert.Empty(right.Records);
        peer.Start(right);
        var reads = Assert.IsAssignableFrom<IReadControl>(peer);
        reads.PauseReading();
        right.Hub.RunReadyWork();
        Assert.Empty(right.Records);
        reads.ResumeReading();
        reads.ResumeReading();
        right.Hub.RunReadyWork();
        reads.PauseReading();
        reads.ResumeReading();
        right.Hub.RunReadyWork();
        Assert.Equal(new byte[] { 1, 2, 3 }, Assert.Single(right.Records));
        Assert.Empty(left.Completions);
        Assert.Equal(3, queue.QueuedBytes);
        left.Hub.RunReadyWork();
        Assert.Equal(41UL, Assert.Single(left.Completions));
        Assert.Equal(1, left.Notifications);
        Assert.False(notifications.TryRequestNotification());
        Assert.Equal(0, queue.QueuedBytes);
        Assert.Equal(3, capacity.RecordCapacity.Available);
        Assert.Equal(3, capacity.RecordCapacity.Limit);
        var rejected = sender.Submit([1, 2, 3, 4], 43);
        Assert.Equal(ErrorCode.Overload, rejected.Reason);
        Assert.Equal(FailureCategory.Write, rejected.Failure);
        right.Hub.RunReadyWork();
        Assert.Single(right.Records);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_abort_pending_records_and_ignore_a_queued_receipt_on_disconnect(
        bool received
    )
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        using var sender = first.Bind(left.Hub, Client);
        using var peer = second.Bind(right.Hub, Provider);
        sender.Start(left);
        peer.Start(right);
        Assert.Equal(SubmissionKind.Pending, sender.Submit([1], 3).Kind);
        if (received)
            right.Hub.RunReadyWork();
        peer.Dispose();
        peer.Dispose();
        sender.Dispose();
        left.Hub.RunReadyWork();
        right.Hub.RunReadyWork();
        Assert.Equal(received ? 1 : 0, right.Records.Count);
        Assert.Empty(left.Completions);
        Assert.Equal(1, left.Disconnects);
        Assert.Equal(1, right.Disconnects);
        Assert.Equal(0, ((IQueuingDriver)sender).QueuedBytes);
        Assert.Equal(ErrorCode.ConnectionLoss, sender.Submit([2], 4).Reason);
    }

    [Fact]
    public void should_withdraw_the_receipt_if_the_receiver_disconnects_in_the_callback()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        using var sender = first.Bind(left.Hub, Client);
        using var peer = second.Bind(right.Hub, Provider);
        sender.Start(left);
        peer.Start(right);
        right.OnReceive = peer.Dispose;
        Assert.Equal(SubmissionKind.Pending, sender.Submit([1], 17).Kind);
        right.Hub.RunReadyWork();
        left.Hub.RunReadyWork();
        Assert.Single(right.Records);
        Assert.Empty(left.Completions);
        Assert.Equal(1, left.Disconnects);
        Assert.Equal(1, right.Disconnects);
    }

    [Fact]
    public void should_suppress_a_capacity_callback_after_reentrant_shutdown()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        using var sender = first.Bind(left.Hub, Client);
        using var peer = second.Bind(right.Hub, Provider);
        sender.Start(left);
        peer.Start(right);
        left.OnCompletion = _ => sender.Dispose();
        Assert.Equal(SubmissionKind.Pending, sender.Submit([1], 11).Kind);
        Assert.True(((IWriteNotifications)sender).TryRequestNotification());
        right.Hub.RunReadyWork();
        left.Hub.RunReadyWork();
        Assert.Equal(11UL, Assert.Single(left.Completions));
        Assert.Equal(0, left.Notifications);
        Assert.Equal(1, left.Disconnects);
    }

    [Fact]
    public void should_release_a_paused_sender_when_the_peer_hub_stops()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        using var sender = first.Bind(left.Hub, Client);
        using var peer = second.Bind(right.Hub, Provider);
        sender.Start(left);
        peer.Start(right);
        ((IReadControl)peer).PauseReading();
        Assert.Equal(SubmissionKind.Pending, sender.Submit([1], 1).Kind);
        Assert.True(right.Hub.StopAsync(() => { }).IsCompletedSuccessfully);
        left.Hub.RunReadyWork();
        Assert.Empty(left.Completions);
        Assert.Equal(1, left.Disconnects);
        Assert.Equal(0, ((IQueuingDriver)sender).QueuedBytes);
    }

    [Fact]
    public void should_cancel_transfer_when_an_unclaimed_port_is_disposed()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        using var sender = first.Bind(left.Hub, Provider);
        sender.Start(left);
        Assert.Equal(SubmissionKind.Pending, sender.Submit([2], 1).Kind);
        second.Dispose();
        Assert.Throws<ObjectDisposedException>(() => second.Bind(right.Hub, Client));
        left.Hub.RunReadyWork();
        Assert.Equal(1, left.Disconnects);
        Assert.Empty(left.Completions);
    }

    [Fact]
    public void should_propagate_receiver_exceptions_and_never_repeat_the_record()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        using var sender = first.Bind(left.Hub, Provider);
        using var peer = second.Bind(right.Hub, Client);
        sender.Start(left);
        peer.Start(right);
        var failure = new IOException();
        right.OnReceive = () => throw failure;
        Assert.Equal(SubmissionKind.Pending, sender.Submit([1], 6).Kind);
        Assert.Same(failure, Assert.Throws<IOException>(() => right.Hub.RunReadyWork()));
        right.Hub.RunReadyWork();
        left.Hub.RunReadyWork();
        Assert.Single(right.Records);
        Assert.Equal(6UL, Assert.Single(left.Completions));
    }

    [Fact]
    public async Task should_complete_both_directions_on_dedicated_hubs_during_reentrant_submissions()
    {
        var left = new Receiver();
        var right = new Receiver();
        var (first, second) = WorkerPort.CreatePair();
        var leftThread = left.Hub.Start();
        var rightThread = right.Hub.Start();
        try
        {
            Assert.NotSame(leftThread, rightThread);
            await Task.WhenAll(RunAsync(left, first, Client), RunAsync(right, second, Provider))
                .WaitAsync(TimeSpan.FromSeconds(10), TestContext.Current.CancellationToken);
        }
        finally
        {
            await Task.WhenAll(left.Hub.StopAsync(() => { }), right.Hub.StopAsync(() => { }));
        }
        foreach (var endpoint in new[] { left, right })
        {
            Assert.Equal(Enumerable.Range(1, 256).Select(i => (ulong)i), endpoint.Completions);
            Assert.Equal(
                Enumerable.Range(1, 256),
                endpoint.Records.Select(record => BitConverter.ToInt32(record))
            );
        }
    }
}
