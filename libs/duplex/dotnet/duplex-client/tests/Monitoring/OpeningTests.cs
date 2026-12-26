using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests.Monitoring;

public class OpeningTests : ClientMonitorSetup
{
    [Theory]
    [InlineData(ErrorCode.Denial)]
    [InlineData(ErrorCode.Overload)]
    [InlineData(ErrorCode.VersionMismatch)]
    [InlineData(ErrorCode.ClosedChannel)]
    public void should_report_a_refusal_once_as_a_failed_opening(ErrorCode reason)
    {
        var channel = CreateMember();
        hub.RunReadyWork();
        var refusal = new Control(FrameKind.Refuse) { Reason = reason };

        Receive(Login.Definition, refusal);
        Receive(Login.Definition, refusal);
        hub.RunReadyWork();

        AssertFailure(channel, reason, OpeningState.Opening);
    }

    [Fact]
    public void should_report_a_timeout_once_as_a_failed_opening()
    {
        var channel = CreateUser(HealthCheck.Default);
        hub.RunReadyWork();

        for (var check = 0; check < 6; check++)
        {
            now += HealthCheck.Default.Interval;
            hub.RunReadyWork();
        }

        AssertFailure(channel, ErrorCode.Timeout, OpeningState.Opening);
    }

    [Fact]
    public void should_report_an_unusable_acknowledgement_as_a_failed_opening()
    {
        var channel = CreateMember();
        hub.RunReadyWork();

        Receive(Login.Definition, CreateAck(Login.Definition, [0xFF]));
        hub.RunReadyWork();

        AssertFailure(channel, ErrorCode.MalformedMessage, OpeningState.Opening);
    }

    [Fact]
    public void should_report_a_security_failure_as_a_failed_opening()
    {
        var security = new RecordSecurity();
        var secured = new Transport(hub, new QueuingDriver(), security, MonitorSetup.Options);
        var channel = new UserChannel(
            secured,
            new UserRouter(),
            new ChannelOptions
            {
                WithoutHealthCheck = true,
                Observer = ChannelMetricsCollector.Instance,
            }
        );
        hub.RunReadyWork();
        security.IsRejecting = true;

        secured.Receive([0]);

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.Equal(
            [LogEventKind.OpeningFailed, LogEventKind.TransportEnded],
            MonitorSetup.TakeEvents(secured).Select(entry => entry.Kind)
        );
    }

    [Fact]
    public void should_separate_an_open_that_waits_for_capacity()
    {
        var channel = CreateUser();
        driver.QueuedBytes = FullQueue;
        hub.RunReadyWork();
        Assert.Equal(OpeningState.WaitingForOutput, ReadState(channel));

        driver.QueuedBytes = 0;
        now += RetryMilliseconds;
        hub.RunReadyWork();
        Assert.Equal(OpeningState.Opening, ReadState(channel));
        driver.QueuedBytes = FullQueue;
        Receive(Calculation.Definition, new Control(FrameKind.Listen));
        transport.Disconnect();

        AssertFailure(channel, ErrorCode.ConnectionLoss, OpeningState.WaitingForOutput);
    }

    [Theory]
    [InlineData(ErrorCode.ClosedChannel, LogSeverity.Information)]
    [InlineData(ErrorCode.Denial, LogSeverity.Information)]
    [InlineData(ErrorCode.Overload, LogSeverity.Warning)]
    public void should_report_a_local_close_before_the_session_as_a_close(
        ErrorCode reason,
        LogSeverity severity
    )
    {
        var channel = CreateUser();
        hub.RunReadyWork();

        channel.Close(reason);

        var entry = Assert.Single(MonitorSetup.TakeEvents(transport));
        Assert.Equal(LogEventKind.ChannelClosed, entry.Kind);
        Assert.Equal(severity, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(OpeningState.Opening, entry.OpeningState);
    }

    [Fact]
    public void should_report_a_session_that_the_peer_closes_for_overload()
    {
        var channel = CreateUser();
        hub.RunReadyWork();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        Assert.Equal(OpeningState.Active, ReadState(channel));

        Receive(
            Calculation.Definition,
            new Control(FrameKind.Close) { Reason = ErrorCode.Overload },
            connection: 1
        );
        hub.RunReadyWork();

        var final = MonitorSetup.ReadDetailed(channel);
        Assert.Equal(ChannelPhase.Ended, final.Phase);
        Assert.Equal(1, final.Counters.SessionsStarted);
        Assert.Equal(1, final.Counters.SessionsEnded);
        Assert.Equal(0, final.Counters.OverloadCloses);
        var entries = MonitorSetup.TakeEvents(transport);
        Assert.Equal(
            [LogEventKind.SessionActivated, LogEventKind.SessionEnded, LogEventKind.ChannelClosed],
            entries.Select(entry => entry.Kind)
        );
        Assert.All(
            entries,
            entry =>
            {
                Assert.Equal(Role.Client, entry.Role);
                Assert.Equal(1, entry.Session);
                Assert.Equal(LogSeverity.Information, entry.Severity);
            }
        );
    }
}
