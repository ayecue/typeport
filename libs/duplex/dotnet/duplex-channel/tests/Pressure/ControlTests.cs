using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Pressure;

public class ControlTests
{
    [Fact]
    public void should_respond_to_ping_before_the_sibling_wakeup()
    {
        var fixture = new ControlSetup();
        fixture.Receive(new Control(FrameKind.Ping));
        fixture.CheckControl("Pong");
    }

    [Fact]
    public void should_ping_before_the_sibling_wakeup()
    {
        var fixture = new ControlSetup();
        fixture.now = 100;
        fixture.CheckControl("Ping");
    }

    [Fact]
    public void should_listen_after_peer_close_before_the_sibling_wakeup()
    {
        var fixture = new ControlSetup();
        fixture.Receive(new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel });
        fixture.CheckControl("Listen");
        Assert.Null(fixture.calculator.Connection);
    }

    [Fact]
    public void should_replay_the_ack_before_the_sibling_wakeup()
    {
        var fixture = new ControlSetup();
        var connection = fixture.calculator.Connection;
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        fixture.CheckControl($"Ack(id 7, connection {connection},");
    }

    [Theory]
    [InlineData(true, ErrorCode.VersionMismatch)]
    [InlineData(false, ErrorCode.Busy)]
    public void should_refuse_another_open_before_the_sibling_wakeup(
        bool incompatible,
        ErrorCode reason
    )
    {
        var fixture = new ControlSetup();
        var open = FragmentSetup.CreateOpen(Calculation.Definition);
        open.Id = 8;
        if (incompatible)
            open.Fingerprint ^= 1;
        fixture.Receive(open);
        fixture.CheckControl($"Refuse(id 8, reason {reason},");
    }

    [Fact]
    public void should_drop_health_checks_and_replays_at_the_byte_limit()
    {
        var fixture = new ControlSetup();
        fixture.driver.QueuedBytes = ControlSetup.Full;
        fixture.now = 100;
        fixture.transport.Hub.RunReadyWork();
        fixture.Receive(new Control(FrameKind.Ping));
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Empty(fixture.ReadFrames());
        fixture.driver.QueuedBytes = 0;
        fixture.CheckRejection();
    }

    [Fact]
    public void should_resume_only_the_current_handshake_after_blocked_controls()
    {
        var fixture = new ControlSetup();
        fixture.driver.QueuedBytes = ControlSetup.Full;
        fixture.Receive(new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel });
        var probe = FragmentSetup.CreateOpen(Calculation.Definition);
        probe.Fingerprint ^= 1;
        fixture.Receive(probe);
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Empty(fixture.ReadFrames());
        Assert.Null(fixture.calculator.Connection);
        Assert.Equal(1, fixture.driver.NotificationRequests);
        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        Assert.Collection(
            fixture.ReadFrames(),
            frame => Assert.StartsWith("Failure(id 40,", frame),
            frame => Assert.StartsWith("Ack(id 7,", frame)
        );
        Assert.NotNull(fixture.calculator.Connection);
        Assert.False(fixture.transport.Writer.IsWaitingForCapacity);
    }
}
