using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Pressure;

public class ControlTests : ControlSetup
{
    [Fact]
    public void should_respond_to_ping_before_the_sibling_wakeup()
    {
        Receive(new Control(FrameKind.Ping));
        CheckControl("Pong");
    }

    [Fact]
    public void should_ping_before_the_sibling_wakeup()
    {
        now = 100;
        CheckControl("Ping");
    }

    [Fact]
    public void should_listen_after_peer_close_before_the_sibling_wakeup()
    {
        Receive(new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel });
        CheckControl("Listen");
        Assert.Null(calculator.Connection);
    }

    [Fact]
    public void should_replay_the_ack_before_the_sibling_wakeup()
    {
        var connection = calculator.Connection;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        CheckControl($"Ack(id 7, connection {connection},");
    }

    [Theory]
    [InlineData(true, ErrorCode.VersionMismatch)]
    [InlineData(false, ErrorCode.Busy)]
    public void should_refuse_another_open_before_the_sibling_wakeup(
        bool incompatible,
        ErrorCode reason
    )
    {
        var open = FragmentSetup.CreateOpen(Calculation.Definition);
        open.Id = 8;
        if (incompatible)
            open.Fingerprint ^= 1;
        Receive(open);
        CheckControl($"Refuse(id 8, reason {reason},");
    }

    [Fact]
    public void should_drop_health_checks_and_replays_at_the_byte_limit()
    {
        driver.QueuedBytes = Full;
        now = 100;
        transport.Hub.RunReadyWork();
        Receive(new Control(FrameKind.Ping));
        transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Empty(ReadFrames());
        driver.QueuedBytes = 0;
        CheckRejection();
    }

    [Fact]
    public void should_resume_only_the_current_handshake_after_blocked_controls()
    {
        driver.QueuedBytes = Full;
        Receive(new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel });
        var probe = FragmentSetup.CreateOpen(Calculation.Definition);
        probe.Fingerprint ^= 1;
        Receive(probe);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Empty(ReadFrames());
        Assert.Null(calculator.Connection);
        Assert.Equal(1, driver.NotificationRequests);
        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        Assert.Collection(
            ReadFrames(),
            frame => Assert.StartsWith("Failure(id 40,", frame),
            frame => Assert.StartsWith("Ack(id 7,", frame)
        );
        Assert.NotNull(calculator.Connection);
        Assert.False(transport.Writer.IsWaitingForCapacity);
    }
}
