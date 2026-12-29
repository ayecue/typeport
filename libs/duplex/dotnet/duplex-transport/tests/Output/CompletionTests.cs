using System.Reflection;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Tests.Output;

public class CompletionTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_serialize_reentrant_handshakes_and_application_records(bool pending)
    {
        var output = new SubmissionSetup();
        var sender = output.Sender;
        output.Write(3);
        output.Hub.RunReadyWork();
        Assert.False(sender.CanSend());
        Assert.Empty(output.Records);
        sender.Start();
        output.OnSubmit = number =>
        {
            Assert.False(sender.CanSend());
            if (number == 1)
            {
                sender.SendHandshake([2]);
                output.Writer.FlushAll();
                Assert.Single(output.Records);
            }
            return pending ? Submission.Pending : Submission.Complete;
        };
        sender.SendHandshake([1]);
        if (pending)
        {
            output.Resume();
            sender.CompleteWrite(2);
            Assert.True(sender.IsPending);
            Assert.Single(output.Records);
            sender.CompleteWrite(1);
            sender.CompleteWrite(1);
            Assert.True(sender.IsPending);
            Assert.Equal(1, output.Observer.Completed);
            sender.CompleteWrite(2);
        }
        output.Writer.FlushAll();
        sender.CompleteWrite(3);
        sender.CompleteWrite(3);
        Assert.False(sender.HasPendingOutput);
        Assert.Equal([1UL, 2UL, 3UL], output.Records.Select(r => r.Sequence));
        Assert.Equal(new byte[] { 1 }, output.Records[0].Bytes);
        Assert.Equal(new byte[] { 2 }, output.Records[1].Bytes);
        Assert.Equal(3, output.Records[2].Bytes[^1]);
        Assert.Equal(3, output.Observer.Completed);
        Assert.Equal(output.Records.Select(r => r.Bytes.LongLength), output.Observer.Submitted);
    }

    [Fact]
    public void should_send_identical_bytes_without_receipts_in_untracked_mode()
    {
        var tracked = new SubmissionSetup();
        var direct = new SubmissionSetup(WriteCompletion.Untracked);
        direct.OnSubmit = sequence =>
        {
            direct.Sender.CompleteWrite(sequence);
            return Submission.Untracked;
        };
        foreach (var output in new[] { direct, tracked })
        {
            output.Sender.Start();
            output.Sender.SendHandshake([2, 0, 1]);
            output.Write(3);
            output.Hub.RunReadyWork();
            Assert.Null(output.Session.EndReason);
            Assert.Equal(2, output.Records.Count);
        }
        Assert.Equal(tracked.Records.Select(r => r.Bytes), direct.Records.Select(r => r.Bytes));
        Assert.All(direct.Records, record => Assert.Equal(0UL, record.Sequence));
        Assert.Equal(0, direct.Observer.Completed);
    }

    [Theory]
    [InlineData(WriteCompletion.Tracked, SubmissionKind.Untracked)]
    [InlineData(WriteCompletion.Tracked, (SubmissionKind)0)]
    [InlineData(WriteCompletion.Untracked, SubmissionKind.Pending)]
    [InlineData(WriteCompletion.Untracked, SubmissionKind.Complete)]
    public void should_reject_invalid_results(WriteCompletion mode, SubmissionKind kind)
    {
        var output = new SubmissionSetup(mode);
        output.Sender.Start();
        output.OnSubmit = _ =>
            kind switch
            {
                SubmissionKind.Complete => Submission.Complete,
                SubmissionKind.Pending => Submission.Pending,
                SubmissionKind.Untracked => Submission.Untracked,
                _ => default,
            };
        output.Sender.SendHandshake([1]);
        Assert.Equal(ErrorCode.ConnectionLoss, output.Session.EndReason);
        Assert.Equal(0, output.Observer.Completed);
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void should_preserve_the_first_failure_after_an_early_receipt(bool failed, bool ended)
    {
        var output = new SubmissionSetup();
        output.Sender.Start();
        output.OnSubmit = sequence =>
        {
            output.Sender.CompleteWrite(sequence);
            if (ended)
                output.Disconnect(ErrorCode.Insecure, FailureCategory.Security);
            return failed
                ? Submission.Fail(ErrorCode.Overload, FailureCategory.Write)
                : Submission.Pending;
        };
        output.Sender.SendHandshake([1]);
        output.Sender.CompleteWrite(1);
        Assert.Equal(
            ended ? ErrorCode.Insecure
                : failed ? ErrorCode.Overload
                : ErrorCode.ConnectionLoss,
            output.Session.EndReason
        );
        Assert.Equal(
            ended ? FailureCategory.Security
                : failed ? FailureCategory.Write
                : null,
            output.Failure
        );
        Assert.True(output.FailedDuringSubmission);
        Assert.Equal(0, output.Observer.Completed);
        Assert.False(output.Sender.HasPendingOutput);
    }

    [Fact]
    public void should_fail_before_reusing_a_sequence()
    {
        var output = new SubmissionSetup();
        output.Sender.Start();
        typeof(BatchSender)
            .GetField("sequence", BindingFlags.NonPublic | BindingFlags.Instance)!
            .SetValue(output.Sender, ulong.MaxValue - 1);
        output.Sender.SendHandshake([1]);
        output.Sender.SendHandshake([2]);
        Assert.Equal(ulong.MaxValue, Assert.Single(output.Records).Sequence);
        Assert.Equal(ErrorCode.ConnectionLoss, output.Session.EndReason);
        Assert.Equal(1, output.Observer.Completed);
    }

    [Fact]
    public void should_propagate_callback_errors_and_classify_driver_io_errors()
    {
        var output = new SubmissionSetup();
        output.Sender.Start();
        var error = new IOException();
        output.OnSubmit = _ =>
        {
            using var callback = CallbackScope.Enter();
            throw error;
        };
        output.Write(1);
        Assert.Same(error, Assert.Throws<IOException>(output.Writer.Flush));
        Assert.Null(output.Session.EndReason);
        output.OnSubmit = _ => throw error;
        output.Write(2);
        output.Hub.RunReadyWork();
        Assert.Equal(FailureCategory.Write, output.Failure);
        Assert.True(output.FailedDuringSubmission);
        Assert.Equal([1UL, 2UL], output.Records.Select(r => r.Sequence));
    }
}
