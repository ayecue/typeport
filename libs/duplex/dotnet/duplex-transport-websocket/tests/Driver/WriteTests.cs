using System.Net.WebSockets;
using Typeport.Duplex.IO.WebSocket.Tests.Support;

namespace Typeport.Duplex.IO.WebSocket.Tests.Driver;

public class WriteTests
{
    [Fact]
    public void should_complete_a_synchronous_write_without_a_callback()
    {
        var setup = DriverSetup.Start();

        Assert.Equal(Submission.Complete, setup.Driver.Submit([1], 1));
        Assert.Equal(Submission.Complete, setup.Driver.Submit([2], 2));

        setup.Settle();
        Assert.Equal(
            [
                [1],
                [2],
            ],
            setup.Socket.GetSentRecords()
        );
        Assert.Empty(setup.Receiver.CompletedWrites);
        Assert.Equal(0, setup.Driver.QueuedBytes);
    }

    [Fact]
    public void should_complete_a_pending_write_once_on_the_hub()
    {
        var setup = DriverSetup.Start();
        var write = new TaskCompletionSource();
        setup.Socket.HandleSend = () => write.Task;

        Assert.Equal(Submission.Pending, setup.Driver.Submit([1, 2], 7));
        Assert.True(setup.Driver.TryRequestNotification());
        Assert.Equal(2, setup.Driver.QueuedBytes);
        Assert.Equal(0, setup.Driver.RecordCapacity.Available);
        setup.Settle();
        Assert.Empty(setup.Receiver.CompletedWrites);

        write.SetResult();
        setup.RunUntil(() => setup.Receiver.CompletedWrites.Count == 1);
        setup.Settle();

        Assert.Equal([7ul], setup.Receiver.CompletedWrites);
        Assert.Equal(1, setup.Receiver.ResumeCount);
        Assert.Equal(0, setup.Driver.QueuedBytes);
        Assert.False(setup.Driver.TryRequestNotification());
        Assert.Empty(setup.Receiver.Ends);
    }

    [Fact]
    public void should_refuse_a_second_write_with_overload_and_never_retry_it()
    {
        var setup = DriverSetup.Start();
        var write = new TaskCompletionSource();
        setup.Socket.HandleSend = () => write.Task;
        setup.Driver.Submit([1], 1);

        Assert.Equal(Submission.Fail(ErrorCode.Overload), setup.Driver.Submit([2], 2));

        write.SetResult();
        setup.RunUntil(() => setup.Socket.IsDisposed);
        setup.Settle();
        Assert.Equal(
            [
                [1],
            ],
            setup.Socket.GetSentRecords()
        );
        Assert.True(setup.Socket.IsAborted);
        Assert.Empty(setup.Receiver.Ends);
    }

    [Fact]
    public void should_send_a_record_at_the_limit_and_refuse_a_longer_one()
    {
        var setup = DriverSetup.Start(new WebSocketLimits(maxPendingBytes: 2));

        Assert.Equal(Submission.Complete, setup.Driver.Submit([1, 2], 1));
        Assert.Equal(Submission.Fail(ErrorCode.Overload), setup.Driver.Submit([1, 2, 3], 2));

        setup.RunUntil(() => setup.Socket.IsDisposed);
        Assert.Equal(
            [
                [1, 2],
            ],
            setup.Socket.GetSentRecords()
        );
    }

    [Fact]
    public void should_return_a_synchronous_failure()
    {
        var setup = DriverSetup.Start();
        setup.Socket.HandleSend = () => Task.FromException(new WebSocketException("write"));

        Assert.Equal(
            Submission.Fail(ErrorCode.ConnectionLoss, FailureCategory.Write),
            setup.Driver.Submit([1], 1)
        );

        setup.RunUntil(() => setup.Socket.IsDisposed);
        setup.Settle();
        Assert.Empty(setup.Receiver.Ends);
        Assert.Equal(0, setup.Driver.QueuedBytes);
    }

    [Fact]
    public void should_report_a_later_failure_instead_of_a_completion()
    {
        var setup = DriverSetup.Start();
        var write = new TaskCompletionSource();
        setup.Socket.HandleSend = () => write.Task;
        setup.Driver.Submit([1], 1);

        write.SetException(new WebSocketException("write"));

        setup.RunUntil(() => setup.Receiver.Ends.Count == 1 && setup.Driver.QueuedBytes == 0);
        Assert.Equal([(ErrorCode.ConnectionLoss, FailureCategory.Write)], setup.Receiver.Ends);
        Assert.Empty(setup.Receiver.CompletedWrites);
    }
}
