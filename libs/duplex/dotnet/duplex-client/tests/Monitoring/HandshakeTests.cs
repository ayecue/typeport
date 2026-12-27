using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests.Monitoring;

public class HandshakeTests
{
    [Theory]
    [InlineData(ErrorCode.Denial)]
    [InlineData(ErrorCode.Overload)]
    [InlineData(ErrorCode.VersionMismatch)]
    [InlineData(ErrorCode.ClosedChannel)]
    public void should_report_a_refusal_once_as_a_failed_handshake(ErrorCode reason)
    {
        var fixture = new ClientMonitorSetup();
        var channel = fixture.CreateMember();
        fixture.hub.RunReadyWork();
        var refusal = new Control(FrameKind.Refuse) { Reason = reason };

        fixture.Receive(Login.Definition, refusal);
        fixture.Receive(Login.Definition, refusal);
        fixture.hub.RunReadyWork();

        fixture.AssertFailure(channel, reason, HandshakeState.InFlight);
    }

    [Fact]
    public void should_report_a_timeout_once_as_a_failed_handshake()
    {
        var fixture = new ClientMonitorSetup();
        var channel = fixture.CreateUser(HealthCheck.Default);
        fixture.hub.RunReadyWork();

        for (var check = 0; check < 6; check++)
        {
            fixture.now += HealthCheck.Default.Interval;
            fixture.hub.RunReadyWork();
        }

        fixture.AssertFailure(channel, ErrorCode.Timeout, HandshakeState.InFlight);
    }

    [Fact]
    public void should_report_an_unusable_acknowledgement_as_a_failed_handshake()
    {
        var fixture = new ClientMonitorSetup();
        var channel = fixture.CreateMember();
        fixture.hub.RunReadyWork();

        fixture.Receive(Login.Definition, ClientSetup.CreateAck(Login.Definition, [0xFF]));
        fixture.hub.RunReadyWork();

        fixture.AssertFailure(channel, ErrorCode.MalformedMessage, HandshakeState.InFlight);
    }

    [Fact]
    public void should_report_a_security_failure_as_a_failed_handshake()
    {
        var fixture = new ClientMonitorSetup();
        var security = new RecordSecurity();
        var secured = new Transport(
            fixture.hub,
            new QueuingDriver(),
            security,
            MonitorSetup.Options
        );
        var channel = new UserChannel(
            secured,
            new UserRouter(),
            new ChannelOptions
            {
                WithoutHealthCheck = true,
                Observer = ChannelMetricsCollector.Instance,
            }
        );
        fixture.hub.RunReadyWork();
        security.IsRejecting = true;

        secured.Receive([0]);

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.Equal(
            [LogEventKind.HandshakeFailure, LogEventKind.TransportEnd],
            MonitorSetup.TakeEvents(secured).Select(entry => entry.Kind)
        );
    }

    [Fact]
    public void should_separate_an_open_that_waits_for_capacity()
    {
        var fixture = new ClientMonitorSetup();
        var channel = fixture.CreateUser();
        fixture.driver.QueuedBytes = ClientSetup.FullQueue;
        fixture.hub.RunReadyWork();
        Assert.Equal(HandshakeState.Processing, ClientMonitorSetup.ReadState(channel));

        fixture.driver.QueuedBytes = 0;
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();
        Assert.Equal(HandshakeState.InFlight, ClientMonitorSetup.ReadState(channel));
        fixture.driver.QueuedBytes = ClientSetup.FullQueue;
        fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));
        fixture.transport.Disconnect();

        fixture.AssertFailure(channel, ErrorCode.ConnectionLoss, HandshakeState.Processing);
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
        var fixture = new ClientMonitorSetup();
        var channel = fixture.CreateUser();
        fixture.hub.RunReadyWork();

        channel.Close(reason);

        var entry = Assert.Single(MonitorSetup.TakeEvents(fixture.transport));
        Assert.Equal(LogEventKind.ChannelClosure, entry.Kind);
        Assert.Equal(severity, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(HandshakeState.InFlight, entry.HandshakeState);
    }

    [Fact]
    public void should_report_a_session_that_the_peer_closes_for_overload()
    {
        var fixture = new ClientMonitorSetup();
        var channel = fixture.CreateUser();
        fixture.hub.RunReadyWork();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        Assert.Equal(HandshakeState.Success, ClientMonitorSetup.ReadState(channel));

        fixture.Receive(
            Calculation.Definition,
            new Control(FrameKind.Close) { Reason = ErrorCode.Overload },
            connection: 1
        );
        fixture.hub.RunReadyWork();

        var final = MonitorSetup.ReadDetailed(channel);
        Assert.Equal(ChannelPhase.End, final.Phase);
        Assert.Equal(1, final.Counters.SessionsStarted);
        Assert.Equal(1, final.Counters.SessionsEnded);
        Assert.Equal(0, final.Counters.OverloadCloses);
        var entries = MonitorSetup.TakeEvents(fixture.transport);
        Assert.Equal(
            [LogEventKind.SessionActivation, LogEventKind.SessionEnd, LogEventKind.ChannelClosure],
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
