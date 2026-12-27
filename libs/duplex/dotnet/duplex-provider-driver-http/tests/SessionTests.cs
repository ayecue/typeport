using Typeport.Duplex.Internal.Provider.Driver.Http;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Tests.Support;

namespace Typeport.Duplex.Tests;

public sealed class SessionTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_skip_start_after_disconnect_during_configuration(bool cancelOnClose)
    {
        var removed = 0;
        using var session = new Connection(HttpMode.LongPoll, 6, _ => removed++);
        var shutdowns = 0;
        session.Prepare(
            new Hub(),
            transport =>
            {
                transport.OnShutdown += () => shutdowns++;
                transport.Disconnect();
                Assert.Equal(ErrorCode.ConnectionLoss, transport.EndReason);
            },
            null,
            null,
            cancelOnClose ? session.CloseToken : CancellationToken.None
        );
        Assert.True(session.CloseToken.IsCancellationRequested);
        Assert.Equal(1, removed);
        Assert.Equal(1, shutdowns);
    }

    [Fact]
    public void should_preserve_the_configuration_error_when_shutdown_throws()
    {
        using var session = new Connection(HttpMode.LongPoll, 6, _ => { });
        var setup = new InvalidOperationException("configuration");
        var shutdowns = 0;
        var error = Record.Exception(() =>
            session.Prepare(
                new Hub(),
                transport =>
                {
                    transport.OnShutdown += () =>
                    {
                        shutdowns++;
                        throw new ApplicationException("cleanup");
                    };
                    throw setup;
                },
                null,
                null,
                session.CloseToken
            )
        );
        Assert.Same(setup, error);
        Assert.True(session.CloseToken.IsCancellationRequested);
        Assert.Equal(1, shutdowns);
    }

    [Fact]
    public void should_release_retention_only_on_acknowledgement_and_refuse_overflow()
    {
        var receiver = new Receiver();
        using var session = new Connection(HttpMode.Events, 6, _ => { });
        session.Start(receiver);
        Assert.Equal(DriverRoles.Provider, session.Roles);
        Assert.Equal(Capabilities.Persistent, session.Capabilities);
        Assert.Equal(WriteCompletion.Untracked, session.WriteCompletion);
        Assert.Equal(16384u, session.StreamWindow);
        Assert.Equal(4, session.RecordCapacity.Limit);
        Assert.Equal(SubmissionKind.Untracked, session.Submit([1], 0).Kind);
        Assert.Equal(SubmissionKind.Untracked, session.Submit([2], 0).Kind);
        Assert.Equal(6, session.QueuedBytes);
        Assert.True(((IWriteNotifications)session).TryRequestNotification());
        session.HandOff(2);
        receiver.Hub.RunReadyWork();
        Assert.Equal(1, receiver.Resumed);
        Assert.Equal(0, session.QueuedBytes);
        Assert.Equal(0, session.RecordCapacity.Available);
        Assert.True(((IWriteNotifications)session).TryRequestNotification());
        Assert.False(session.TryAcknowledge(3));
        Assert.True(session.TryAcknowledge(1));
        receiver.Hub.RunReadyWork();
        Assert.Equal(2, receiver.Resumed);
        Assert.Equal(1, session.RecordCapacity.Available);
        Assert.Equal(SubmissionKind.Untracked, session.Submit([3], 0).Kind);
        Assert.Equal(ErrorCode.Overload, session.Submit([4], 0).Reason);
        Assert.True(session.CloseToken.IsCancellationRequested);
        Assert.Equal(ErrorCode.ConnectionLoss, session.Submit([5], 0).Reason);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_resume_once_when_capacity_and_subscription_arrive_in_either_order(
        bool subscribeFirst
    )
    {
        var receiver = new Receiver();
        using var session = new Connection(HttpMode.Events, 9, _ => { });
        session.Start(receiver);
        var notifications = (IWriteNotifications)session;
        for (ulong sequence = 1; sequence <= 3; sequence++)
            Assert.Equal(SubmissionKind.Untracked, session.Submit([1], sequence).Kind);
        if (subscribeFirst)
        {
            Assert.True(notifications.TryRequestNotification());
            Assert.True(notifications.TryRequestNotification());
        }
        session.HandOff(1);
        session.HandOff(1);
        if (!subscribeFirst)
        {
            Assert.True(session.TryAcknowledge(1));
            Assert.True(notifications.TryRequestNotification());
        }
        receiver.Hub.RunReadyWork();
        Assert.Equal(1, receiver.Resumed);
        Assert.True(notifications.TryRequestNotification());
        receiver.Hub.RunReadyWork();
        Assert.Equal(1, receiver.Resumed);
        Assert.True(session.TryAcknowledge(2));
        receiver.Hub.RunReadyWork();
        Assert.Equal(2, receiver.Resumed);
    }

    [Fact]
    public async Task should_cancel_a_paused_post_on_close()
    {
        var receiver = new Receiver();
        using var session = new Connection(HttpMode.Stream, 3, _ => { });
        session.Start(receiver);
        var reads = (IReadControl)session;
        Assert.Equal(SubmissionKind.Untracked, session.Submit([8], 1).Kind);
        var token = session.CloseToken;
        var post = session.ReceiveAsync(receiver.Hub, new byte[] { 1, 6 }, token);
        Assert.False(post.IsCompleted);
        Assert.False(await session.ReceiveAsync(receiver.Hub, new byte[] { 1, 7 }, token));
        Assert.False((await session.CollectAsync(1, 0, true, token)).Release);
        reads.PauseReading();
        receiver.Hub.RunReadyWork();
        Assert.True((await session.CollectAsync(1, 0, true, token)).Release);
        session.Dispose();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            post.WaitAsync(TimeSpan.FromSeconds(3), TestContext.Current.CancellationToken)
        );
        reads.ResumeReading();
        Assert.False(await session.ReceiveAsync(receiver.Hub, new byte[] { 1, 8 }, token));
    }

    [Fact]
    public async Task should_release_stream_to_acknowledge_when_post_is_paused()
    {
        var token = TestContext.Current.CancellationToken;
        var receiver = new Receiver();
        receiver.Hub.Start();
        using var session = new Connection(HttpMode.Stream, 3, _ => { });
        session.Start(receiver);
        var paused = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var received = new List<byte>();
        receiver.Input = batch =>
        {
            received.Add(batch.Single());
            if (received.Count == 1)
            {
                session.Submit([8], 0);
                ((IReadControl)session).PauseReading();
                paused.SetResult();
            }
        };
        try
        {
            var post = session.ReceiveAsync(
                receiver.Hub,
                new byte[] { 1, 6, 1, 7 },
                session.CloseToken
            );
            await paused.Task.WaitAsync(TimeSpan.FromSeconds(3), token);
            var (records, last, _) = await session.CollectAsync(0, 0, true, token);
            Assert.Equal(new byte[] { 2, 1, 8 }, Assert.Single(records));
            session.HandOff(last);
            var release = await session.CollectAsync(1, 0, true, token);
            Assert.True(release.Release);
            Assert.True(session.TryAcknowledge(1));
            Assert.True(await session.ReceiveAsync(receiver.Hub, Array.Empty<byte>(), token));
            Assert.Single(received);
            Assert.False(post.IsCompleted);
            receiver.Hub.Post(((IReadControl)session).ResumeReading);
            Assert.True(await post.WaitAsync(TimeSpan.FromSeconds(3), token));
            Assert.Equal(new byte[] { 6, 7 }, received);
            Assert.Equal(SubmissionKind.Untracked, session.Submit([9], 1).Kind);
            ((IReadControl)session).PauseReading();
            Assert.False((await session.CollectAsync(2, 0, true, token)).Release);
        }
        finally
        {
            await receiver.Hub.StopAsync(session.Dispose);
        }
    }
}
