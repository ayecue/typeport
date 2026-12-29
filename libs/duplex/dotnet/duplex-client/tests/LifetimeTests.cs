using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests;

public class LifetimeTests
{
    [Fact]
    public void should_close_for_good_when_the_provider_closes()
    {
        var fixture = new ClientSetup();
        fixture.CreateUser();
        fixture.hub.RunReadyWork();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        fixture.driver.ReadFrames();

        fixture.Receive(
            Calculation.Definition,
            new Control(FrameKind.Close) { Reason = ErrorCode.Panic },
            1
        );
        fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));
        fixture.hub.RunReadyWork();

        Assert.Equal(["ack:1", "end:Panic", "close:Panic"], fixture.events);
        Assert.Empty(fixture.driver.ReadFrames());
    }

    [Fact]
    public void should_tell_the_provider_when_an_active_connection_times_out()
    {
        var fixture = new ClientSetup();
        fixture.CreateUser(HealthCheck.Default);
        fixture.hub.RunReadyWork();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        fixture.driver.ReadFrames();

        for (var check = 0; check < 4; check++)
        {
            fixture.now += HealthCheck.Default.Interval;
            fixture.hub.RunReadyWork();
        }

        Assert.Equal(["Ping", "Ping", "Ping", "Close(Timeout)"], fixture.driver.ReadFrames());
        Assert.Equal(["ack:1", "end:Timeout", "close:Timeout"], fixture.events);
    }

    [Fact]
    public void should_let_a_new_channel_open_from_the_close_callback()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        UserChannel? next = null;
        channel.OnClose += _ => next = fixture.CreateUser();
        fixture.hub.RunReadyWork();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));

        channel.Close();
        fixture.hub.RunReadyWork();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));

        Assert.Equal(1u, next?.Connection);
        Assert.Equal(
            ["ack:1", "end:ClosedChannel", "close:ClosedChannel", "ack:1"],
            fixture.events
        );
    }

    [Fact]
    public void should_close_locally_on_a_disconnect_during_handshake()
    {
        var fixture = new ClientSetup();
        fixture.CreateUser();
        fixture.hub.RunReadyWork();

        fixture.transport.Disconnect();
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(["close:ConnectionLoss"], fixture.events);
    }
}
