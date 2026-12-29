using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Typecast.Stream.Read;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Output;

public class SubmissionTests
{
    [Fact]
    public void should_preserve_record_boundaries_across_direct_and_queued_writes()
    {
        var hub = new Hub();
        var (client, server) = ConnectSockets();
        using var closing = client;
        using var driver = StreamDriver.CreateFromTcpClient(server, BothRoles);
        var receiver = new RecordingReceiver(hub);
        driver.Start(receiver);
        var expected = new MemoryStream();
        var completions = new List<string>();
        ulong sequence = 0;
        foreach (var size in new[] { 1, 127, 128, 2046, 2047, 16383, 16384, 16385, 32 })
        {
            var record = new byte[size];
            Array.Fill(record, (byte)size);
            expected.Write(Enclose(record));
            var submission = driver.Submit(record, ++sequence);
            if (submission.Kind == SubmissionKind.Complete)
                continue;
            Assert.Equal(SubmissionKind.Pending, submission.Kind);
            completions.Add($"complete {sequence}");
            RunUntil(hub, () => receiver.Events.Count == completions.Count);
        }
        var received = new byte[expected.Length];
        client.GetStream().ReadExactly(received);
        Assert.Equal(expected.ToArray(), received);
        Assert.Equal(completions, receiver.Events);
        Assert.Contains("complete 6", completions);
    }

    [Fact]
    public void should_refuse_a_second_record_until_the_first_completes()
    {
        var hub = new Hub();
        var receiver = new RecordingReceiver(hub);
        using var stream = new BlockedStream();
        stream.DisposeRelease.Set();
        using var driver = StreamDriver.CreateFromStream(stream, BothRoles);
        var capacity = (IRecordCapacity)driver;
        driver.Start(receiver);
        Assert.Equal(capacity.RecordCapacity.Limit, capacity.RecordCapacity.Available);
        Assert.Equal(SubmissionKind.Pending, driver.Submit(new byte[10], 1).Kind);

        var refusal = driver.Submit(new byte[20], 2);

        Assert.Equal(SubmissionKind.Failure, refusal.Kind);
        Assert.Equal(ErrorCode.Overload, refusal.Reason);
        Assert.Null(refusal.Failure);
        Assert.Equal(0, capacity.RecordCapacity.Available);
        Assert.Equal(10, driver.QueuedBytes);
        stream.WriteRelease.Release(2);
        RunUntil(hub, () => !receiver.Events.IsEmpty);
        Assert.Equal(["complete 1"], receiver.Events);
        Assert.Equal(SubmissionKind.Pending, driver.Submit(new byte[20], 3).Kind);
        RunUntil(hub, () => receiver.Events.Count == 2);
        Assert.Equal(["complete 1", "complete 3"], receiver.Events);
    }

    [Fact]
    public void should_refuse_a_record_that_the_peer_would_reject()
    {
        var hub = new Hub();
        using var driver = StreamDriver.CreateFromStream(new SuppliedStream([]), BothRoles);
        driver.Start(new RecordingReceiver(hub));

        var refusal = driver.Submit(new byte[RecordStream.DefaultMaxRecordBytes + 1], 1);

        Assert.Equal(ErrorCode.Overload, refusal.Reason);
        Assert.Null(refusal.Failure);
    }

    [Theory]
    [InlineData(StreamOperation.Write, "disconnect Write")]
    [InlineData(StreamOperation.Flush, "disconnect Flush")]
    public void should_not_complete_a_failed_record(StreamOperation operation, string expected)
    {
        var hub = new Hub();
        var receiver = new RecordingReceiver(hub);
        using var driver = StreamDriver.CreateFromStream(new FailingStream(operation), BothRoles);
        driver.Start(receiver);

        driver.Submit([1], 1);

        RunUntil(hub, () => !receiver.Events.IsEmpty);
        Assert.Equal([expected], receiver.Events);
        Assert.Equal(SubmissionKind.Pending, driver.Submit([2], 2).Kind);
        Assert.Equal(0, driver.QueuedBytes);
    }

    [Fact]
    public void should_report_a_failed_direct_write_synchronously()
    {
        var hub = new Hub();
        var (client, server) = ConnectSockets();
        using var closing = client;
        using var driver = StreamDriver.CreateFromTcpClient(server, BothRoles);
        var receiver = new RecordingReceiver(hub);
        // Otherwise the reader could report the closed socket first.
        ((IReadControl)driver).PauseReading();
        driver.Start(receiver);
        server.Client.Dispose();

        var failure = driver.Submit([1], 1);

        Assert.Equal(SubmissionKind.Failure, failure.Kind);
        Assert.Equal(ErrorCode.ConnectionLoss, failure.Reason);
        Assert.Equal(FailureCategory.Write, failure.Failure);
        RunUntil(hub, () => !receiver.Events.IsEmpty);
        Assert.Equal(["disconnect Write"], receiver.Events);
    }
}
