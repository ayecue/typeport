using System.Net.WebSockets;
using Typeport.Duplex.IO.WebSocket.Tests.Support;

namespace Typeport.Duplex.IO.WebSocket.Tests.Driver;

public class ReadTests
{
    [Fact]
    public void should_read_nothing_before_the_start()
    {
        var setup = new DriverSetup();
        setup.Socket.Add([1]);

        setup.Settle();

        Assert.Equal(0, setup.Socket.ReceiveCount);
    }

    [Fact]
    public void should_reassemble_fragments_and_ignore_text()
    {
        var setup = DriverSetup.Start();
        setup.Socket.Add([1, 2], isEnd: false);
        setup.Socket.Add([], isEnd: false);
        setup.Socket.Add([3]);
        setup.Socket.Add([9], isEnd: false, WebSocketMessageType.Text);
        setup.Socket.Add([9], type: WebSocketMessageType.Text);
        setup.Socket.Add([4]);

        setup.RunUntil(() => setup.Receiver.ReceivedRecords.Count == 2);

        Assert.Equal(
            [
                [1, 2, 3],
                [4],
            ],
            setup.Receiver.ReceivedRecords
        );
    }

    [Fact]
    public void should_accept_a_message_at_the_limit_and_fail_a_longer_one()
    {
        var setup = DriverSetup.Start(new WebSocketLimits(maxBatchBytes: 4));
        setup.Socket.Add([1, 2, 3, 4]);
        setup.Socket.Add([1, 2, 3], isEnd: false);
        setup.Socket.Add([4, 5], isEnd: false);

        setup.RunUntil(() => setup.Receiver.Ends.Count == 1 && setup.Socket.IsDisposed);

        Assert.Equal(
            [
                [1, 2, 3, 4],
            ],
            setup.Receiver.ReceivedRecords
        );
        Assert.Equal([(ErrorCode.Overload, FailureCategory.Framing)], setup.Receiver.Ends);
        Assert.Equal(5, setup.Socket.MaxSpace);
        Assert.True(setup.Socket.IsAborted);
    }

    [Fact]
    public void should_limit_the_length_of_ignored_text()
    {
        var setup = DriverSetup.Start(new WebSocketLimits(maxBatchBytes: 4));
        setup.Socket.Add([1, 2, 3], isEnd: false, WebSocketMessageType.Text);
        setup.Socket.Add([4, 5], isEnd: false, WebSocketMessageType.Text);

        setup.RunUntil(() => setup.Receiver.Ends.Count == 1);

        Assert.Equal([(ErrorCode.Overload, FailureCategory.Framing)], setup.Receiver.Ends);
    }

    [Fact]
    public void should_bound_the_records_that_wait_for_the_hub()
    {
        const int RecordCount = 100;
        var setup = DriverSetup.Start();
        for (var index = 0; index < RecordCount; index++)
            setup.Socket.Add([(byte)index]);

        Thread.Sleep(100);

        Assert.InRange(setup.Socket.ReceiveCount, 1, 9);
        setup.RunUntil(() => setup.Receiver.ReceivedRecords.Count == RecordCount);
        Assert.Equal(
            Enumerable.Range(0, RecordCount).Select(index => new[] { (byte)index }),
            setup.Receiver.ReceivedRecords
        );
    }

    [Fact]
    public void should_bound_the_bytes_that_wait_for_the_hub()
    {
        var setup = DriverSetup.Start();
        for (var index = 0; index < 8; index++)
            setup.Socket.AddLargeRecord();

        Thread.Sleep(200);

        // Two records and a part of the third fill 256 KiB.
        Assert.InRange(setup.Socket.ReceiveCount, 50, 256 / 4);
        setup.RunUntil(() => setup.Receiver.ReceivedRecords.Count == 8);
        Assert.All(
            setup.Receiver.ReceivedRecords,
            record => Assert.Equal(FakeSocket.LargeRecordLength, record.Length)
        );
    }

    [Fact]
    public void should_hold_records_while_paused()
    {
        var setup = DriverSetup.Start();
        setup.Driver.PauseReading();
        setup.Socket.Add([1]);
        setup.Socket.Add([2]);
        setup.Settle();
        Assert.Empty(setup.Receiver.ReceivedRecords);
        Assert.InRange(setup.Socket.ReceiveCount, 0, 1);

        setup.Driver.ResumeReading();

        setup.RunUntil(() => setup.Receiver.ReceivedRecords.Count == 2);
        Assert.Equal(
            [
                [1],
                [2],
            ],
            setup.Receiver.ReceivedRecords
        );
    }

    [Fact]
    public void should_deliver_records_before_a_clean_end()
    {
        var setup = DriverSetup.Start();
        setup.Socket.Add([1]);
        setup.Socket.AddClose();

        setup.RunUntil(() => setup.Receiver.Ends.Count == 1 && setup.Socket.IsDisposed);

        Assert.Equal(
            [
                [1],
            ],
            setup.Receiver.ReceivedRecords
        );
        Assert.Equal([(null, null)], setup.Receiver.Ends);
        Assert.Equal(1, setup.Socket.CloseCount);
        Assert.False(setup.Socket.IsAborted);
    }

    [Fact]
    public void should_report_a_close_within_a_message()
    {
        var setup = DriverSetup.Start();
        setup.Socket.Add([], isEnd: false);
        setup.Socket.AddClose();

        setup.RunUntil(() => setup.Receiver.Ends.Count == 1);

        Assert.Equal([(ErrorCode.ConnectionLoss, FailureCategory.Framing)], setup.Receiver.Ends);
    }

    [Fact]
    public void should_report_a_failed_read_once()
    {
        var setup = DriverSetup.Start();
        setup.Socket.FailReads();

        setup.RunUntil(() => setup.Receiver.Ends.Count == 1 && setup.Socket.IsDisposed);
        setup.Driver.Dispose();
        setup.Settle();

        Assert.Equal([(ErrorCode.ConnectionLoss, FailureCategory.Read)], setup.Receiver.Ends);
    }
}
