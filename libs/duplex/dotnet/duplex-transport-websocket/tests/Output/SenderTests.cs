using System.Net.WebSockets;
using Typeport.Duplex.Internal.IO.WebSocket;
using Typeport.Duplex.IO.WebSocket.Tests.Support;

namespace Typeport.Duplex.IO.WebSocket.Tests.Output;

public class SenderTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_preserve_an_earlier_end_when_it_refuses_a_long_record(bool hasEnded)
    {
        var setup = new SenderSetup(maxPendingBytes: 2) { HasEnded = hasEnded };

        var submission = setup.Send([1, 2, 3], 1);

        Assert.Equal(
            hasEnded ? Submission.Pending : Submission.Fail(ErrorCode.Overload),
            submission
        );
        Assert.Equal(1, setup.EndAttemptCount);
        Assert.Empty(setup.Socket.GetSentRecords());
        Assert.Equal(0, setup.Sender.PendingBytes);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_preserve_an_earlier_end_when_it_refuses_a_second_record(bool hasEnded)
    {
        var setup = new SenderSetup();
        var write = new TaskCompletionSource();
        setup.Socket.HandleSend = () => write.Task;
        Assert.Equal(Submission.Pending, setup.Send([1, 2], 1));
        setup.HasEnded = hasEnded;

        var submission = setup.Send([3], 2);

        Assert.Equal(
            hasEnded ? Submission.Pending : Submission.Fail(ErrorCode.Overload),
            submission
        );
        Assert.Equal(1, setup.EndAttemptCount);
        Assert.Equal(2, setup.Sender.PendingBytes);
        write.SetResult();
        DriverSetup.RunUntil(setup.Hub, () => setup.Sender.PendingBytes == 0);
        Assert.Equal([1ul], setup.Receiver.CompletedWrites);
        Assert.Equal(
            [
                [1, 2],
            ],
            setup.Socket.GetSentRecords()
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_preserve_an_earlier_end_when_a_write_fails(bool hasEnded)
    {
        var setup = new SenderSetup { HasEnded = hasEnded };
        setup.Socket.HandleSend = () => Task.FromException(new WebSocketException("write"));

        var submission = setup.Send([1], 1);

        Assert.Equal(
            hasEnded
                ? Submission.Pending
                : Submission.Fail(ErrorCode.ConnectionLoss, FailureCategory.Write),
            submission
        );
        Assert.Equal(1, setup.EndAttemptCount);
        Assert.Equal(0, setup.Sender.PendingBytes);
    }
}
