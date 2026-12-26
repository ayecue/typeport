using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Output;

public class FailureTests
{
    [Fact]
    public void should_end_on_a_seal_failure_and_preserve_the_exception_through_cleanup()
    {
        var error = new IOException();
        var security = new Protection { OnSeal = () => throw error };
        var output = new SubmissionSetup(security: security)
        {
            OnDisconnect = () => throw new IOException(),
        };
        output.Sender.Start();
        output.Write(1);
        output.AssertFailureDuringPeerSubmission(error);
        Assert.Equal(ErrorCode.Insecure, output.Session.EndReason);
        Assert.Equal(FailureCategory.Security, output.Failure);
        Assert.False(output.Sender.HasPendingOutput);
        Assert.False(output.Hub.RunReadyWork());
        Assert.Equal(1, security.Seals);
        Assert.Empty(output.Observer.Submitted);
        Assert.Empty(output.Records);
    }

    [Fact]
    public void should_preserve_a_disconnect_during_a_failed_seal()
    {
        var error = new ApplicationException();
        var security = new Protection();
        var output = new SubmissionSetup(security: security);
        output.Sender.Start();
        security.OnSeal = () =>
        {
            output.Disconnect(ErrorCode.ConnectionLoss, FailureCategory.Read);
            throw error;
        };
        output.Write(1);

        Assert.Same(error, Record.Exception(() => output.Hub.RunReadyWork()));
        Assert.Equal(ErrorCode.ConnectionLoss, output.Session.EndReason);
        Assert.Equal(FailureCategory.Read, output.Failure);
        Assert.Empty(output.Records);
    }

    [Fact]
    public void should_end_on_a_nested_seal_failure_and_propagate_the_exception()
    {
        var error = new IOException();
        var security = new Protection();
        var output = new SubmissionSetup(security: security);
        output.Sender.Start();
        security.OnSeal = () =>
        {
            using var callback = CallbackScope.Enter();
            throw error;
        };
        output.Write(1);
        output.AssertFailureDuringPeerSubmission(error);
        Assert.Equal(ErrorCode.Insecure, output.Session.EndReason);
        Assert.Equal(FailureCategory.Security, output.Failure);
        Assert.False(output.Sender.CanSend());
        Assert.False(output.Sender.HasPendingOutput);
        Assert.Equal(1, security.Seals);
        Assert.False(output.Hub.RunReadyWork());
        Assert.Empty(output.Records);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_end_on_a_record_capacity_failure_before_submission(bool handshake)
    {
        var output = new SubmissionSetup { OnCapacity = () => throw new IOException() };
        output.Sender.Start();
        output.Write(1);
        if (handshake)
            output.Sender.SendHandshake([2]);
        output.Hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, output.Session.EndReason);
        Assert.Equal(FailureCategory.Write, output.Failure);
        Assert.False(output.Sender.HasPendingOutput);
        Assert.False(output.Writer.HasOutput());
        output.Resume();
        Assert.Empty(output.Records);
        Assert.Equal(0, output.Requests);
    }

    [Fact]
    public void should_resume_ordered_output_after_a_nested_capacity_callback_throws()
    {
        var error = new IOException();
        var output = new SubmissionSetup();
        output.Sender.Start();
        output.OnCapacity = () =>
        {
            using var callback = CallbackScope.Enter();
            throw error;
        };
        output.Write(1);
        output.AssertFailureDuringPeerSubmission(error);
        Assert.Null(output.Session.EndReason);
        Assert.Empty(output.Records);
        Assert.True(output.Hub.RunReadyWork());
        Assert.Single(output.Records);
        Assert.False(output.Hub.RunReadyWork());
    }

    [Fact]
    public void should_preserve_committed_output_when_the_queued_byte_query_throws()
    {
        var hub = new Hub();
        var driver = new QueuingDriver();
        var transport = new Transport(hub, driver);
        transport.RegisterStrategy(new SelectionStrategy());
        var writer = transport.Writer;
        writer.TryBegin(null, SubmissionSetup.Route, 0, 100)!.WriteEncodedMessage(0, null, [1]);
        writer.CommitFrame(writer.FrameNumber);
        writer.ScheduleFlush();
        var error = new ApplicationException();
        driver.OnCapacity = () => throw error;
        Assert.Same(error, Record.Exception(() => hub.RunReadyWork()));
        Assert.Null(transport.EndReason);
        Assert.True(hub.RunReadyWork());
        Assert.Single(driver.SentBatches);
        Assert.False(hub.RunReadyWork());
    }
}
