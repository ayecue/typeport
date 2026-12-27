using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Tests.Output;

public class CapacityTests
{
    [Fact]
    public void should_keep_the_record_and_its_alias_stable_until_the_protected_bytes_fit()
    {
        var reference = new SubmissionSetup(security: new Protection());
        reference.Sender.Start();
        reference.Write(1);
        reference.Writer.Flush();
        var length = Assert.Single(reference.Records).Bytes.Length;
        reference.Write(2);
        reference.Writer.Flush();

        var protection = new Protection();
        var output = new SubmissionSetup(security: protection)
        {
            Capacity = new(length - 1, length),
        };
        output.Sender.Start();
        output.Write(1);
        var bytes = output.Writer.OrderedBytes;
        output.Writer.RequestPromptFlush();
        Assert.Equal(bytes, output.Writer.OrderedBytes);
        output.Write(2);
        output.Writer.FlushAll();
        output.Hub.RunReadyWork();
        Assert.True(output.Writer.IsWaitingForCapacity);
        Assert.Equal(1, output.Requests);
        Assert.Equal(0, protection.Seals);
        Assert.Empty(output.Observer.Submitted);
        output.Capacity = new(length, length);
        output.Resume();
        Assert.False(output.Writer.IsWaitingForCapacity);
        Assert.Equal(2, protection.Seals);
        Assert.Equal(reference.Records.Select(r => r.Bytes), output.Records.Select(r => r.Bytes));
        Assert.Equal(0, output.Writer.OrderedBytes);
    }

    [Fact]
    public void should_preserve_fragment_boundaries_while_waiting()
    {
        var reference = new Egress();
        var waiting = new Egress();
        foreach (var egress in new[] { reference, waiting })
        {
            egress
                .Begin(SubmissionSetup.Route, 0, long.MaxValue)
                .WriteEncodedMessage(0, null, new byte[150_000]);
            Assert.True(egress.CommitFrame());
        }
        var expected = new List<byte[]>();
        var actual = new List<byte[]>();
        while (!reference.IsEmpty)
        {
            reference.Flush(expected.Add);
            var bytes = waiting.PendingBytes;
            waiting.Flush(actual.Add, new(0, int.MaxValue));
            Assert.Equal(bytes, waiting.PendingBytes);
            waiting.Flush(actual.Add, new(int.MaxValue, int.MaxValue));
        }
        Assert.True(waiting.IsEmpty);
        Assert.Equal(expected, actual);
    }

    [Fact]
    public void should_use_the_shared_timer_for_a_handshake_before_application_output()
    {
        var output = new SubmissionSetup(security: new Protection())
        {
            Capacity = new(0, 100),
            Notifies = false,
        };
        output.Sender.Start();
        output.Sender.SendHandshake([1, 2]);
        output.Write(3);
        output.Now = 9;
        output.Hub.RunReadyWork();
        Assert.Empty(output.Records);
        Assert.True(output.Sender.HasPendingOutput);
        output.Now = 10;
        output.Capacity = new(2, 100);
        output.Hub.RunReadyWork();
        Assert.Equal(new byte[] { 1, 2 }, Assert.Single(output.Records).Bytes);
        Assert.True(output.Writer.IsWaitingForCapacity);
        output.Now = 20;
        output.Capacity = new(100, 100);
        output.Hub.RunReadyWork();
        Assert.Equal(2, output.Requests);
        Assert.Equal(2, output.Observer.Completed);
        Assert.False(output.Writer.IsWaitingForCapacity);
    }

    [Fact]
    public void should_check_shutdown_when_the_last_record_fits_on_a_timer()
    {
        var output = new SubmissionSetup { Capacity = new(0, 100), Notifies = false };
        var checks = 0;
        output.Writer.SetShutdownCheck(() => checks++);
        output.Sender.Start();
        output.Write(1);
        output.Hub.RunReadyWork();
        Assert.Equal(0, checks);
        output.Capacity = new(100, 100);
        output.Now = 10;
        output.Hub.RunReadyWork();
        Assert.Single(output.Records);
        Assert.Equal(1, checks);
    }

    [Fact]
    public void should_wait_for_a_submission_started_by_the_capacity_probe()
    {
        var output = new SubmissionSetup();
        output.Sender.Start();
        output.OnSubmit = _ => Submission.Pending;
        output.OnCapacity = () =>
        {
            output.Sender.SendHandshake([1]);
            return output.Capacity;
        };
        output.Write(2);
        output.Hub.RunReadyWork();
        Assert.Equal(new byte[] { 1 }, Assert.Single(output.Records).Bytes);
        Assert.True(output.Writer.HasOutput());
        output.Sender.CompleteWrite(1);
        output.Resume();
        Assert.Equal(2, output.Records.Count);
        Assert.Equal(2, output.Records[1].Bytes[^1]);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_ignore_a_stale_probe_when_a_handshake_reply_reuses_the_buffer(bool throws)
    {
        var output = new SubmissionSetup();
        output.Sender.Start();
        byte[] bytes = [1];
        output.OnCapacity = () =>
        {
            output.Sender.ResumeWrites();
            output.Capacity = new(0, 100);
            output.Sender.SendHandshake(bytes);
            if (throws)
                throw new IOException();
            return new RecordCapacity(100, 100);
        };
        output.Sender.SendHandshake(bytes);
        Assert.Single(output.Records);
        Assert.True(output.Sender.HasPendingOutput);
        output.Capacity = new(100, 100);
        output.Resume();
        Assert.Equal([1UL, 2UL], output.Records.Select(r => r.Sequence));
        Assert.Null(output.Session.EndReason);
    }

    [Fact]
    public void should_cancel_the_timer_and_discard_a_planned_record_on_disconnect()
    {
        var output = new SubmissionSetup { Capacity = new(0, 100), Notifies = false };
        output.Sender.Start();
        output.Write(1);
        output.Hub.RunReadyWork();
        output.Disconnect(ErrorCode.ConnectionLoss, null);
        output.Now = 10;
        Assert.False(output.Hub.RunReadyWork());
        Assert.Equal(0, output.Writer.OrderedBytes);
        Assert.Empty(output.Records);
    }

    [Fact]
    public void should_never_retry_a_hard_limit_refusal()
    {
        var output = new SubmissionSetup { Capacity = new(0, 1) };
        output.Sender.Start();
        output.Write(3);
        output.Hub.RunReadyWork();
        output.Resume();
        Assert.Equal(ErrorCode.Overload, output.Session.EndReason);
        Assert.Single(output.Records);
        Assert.Equal(0, output.Requests);
        Assert.Equal(0, output.Observer.Completed);
    }

    [Fact]
    public void should_stop_before_selection_if_the_capacity_probe_ends_the_transport()
    {
        var output = new SubmissionSetup();
        output.Sender.Start();
        var strategy = output.SubmitDelivery();
        output.OnCapacity = () =>
        {
            output.Disconnect(ErrorCode.ConnectionLoss, null);
            return output.Capacity;
        };
        output.Writer.Flush();
        Assert.Equal(0, strategy.Accepted);
        Assert.Empty(output.Records);
        Assert.Equal(0, output.Writer.StrategyBytes);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_submit_committed_strategy_output_once_even_after_selection_throws(
        bool throws
    )
    {
        var output = new SubmissionSetup { Capacity = new(0, 100) };
        output.Sender.Start();
        var strategy = output.SubmitDelivery();
        if (throws)
        {
            strategy.Failure = new InvalidOperationException();
            Assert.Same(
                strategy.Failure,
                Assert.Throws<InvalidOperationException>(output.Writer.Flush)
            );
        }
        output.Hub.RunReadyWork();
        Assert.Equal(1, strategy.Accepted);
        Assert.Equal(3, output.Writer.OrderedBytes);
        Assert.Equal(0, output.Writer.StrategyBytes);
        Assert.Empty(output.Records);
        output.Write(2);
        output.Capacity = new(100, 100);
        output.Resume();
        Assert.Equal(new byte[] { 1, 2 }, output.Records.Select(r => r.Bytes[^1]));
        Assert.Equal(0, output.Writer.OrderedBytes);
        Assert.Equal(1, strategy.Accepted);
    }
}
