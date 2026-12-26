using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests;

public class LifetimeTests : ClientSetup
{
    [Fact]
    public void should_close_for_good_when_the_provider_closes()
    {
        CreateUser();
        hub.RunReadyWork();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        driver.ReadFrames();

        Receive(
            Calculation.Definition,
            new Control(FrameKind.Close) { Reason = ErrorCode.Panic },
            1
        );
        Receive(Calculation.Definition, new Control(FrameKind.Listen));
        hub.RunReadyWork();

        Assert.Equal(["ack:1", "end:Panic", "close:Panic"], events);
        Assert.Empty(driver.ReadFrames());
    }

    [Fact]
    public void should_tell_the_provider_when_an_active_connection_times_out()
    {
        CreateUser(HealthCheck.Default);
        hub.RunReadyWork();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        driver.ReadFrames();

        for (var check = 0; check < 4; check++)
        {
            now += HealthCheck.Default.Interval;
            hub.RunReadyWork();
        }

        Assert.Equal(["Ping", "Ping", "Ping", "Close(Timeout)"], driver.ReadFrames());
        Assert.Equal(["ack:1", "end:Timeout", "close:Timeout"], events);
    }

    [Fact]
    public void should_let_a_new_channel_open_from_the_close_callback()
    {
        var channel = CreateUser();
        UserChannel? next = null;
        channel.OnClose += _ => next = CreateUser();
        hub.RunReadyWork();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));

        channel.Close();
        hub.RunReadyWork();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));

        Assert.Equal(1u, next?.Connection);
        Assert.Equal(["ack:1", "end:ClosedChannel", "close:ClosedChannel", "ack:1"], events);
    }

    [Fact]
    public void should_close_locally_on_a_disconnect_while_opening()
    {
        CreateUser();
        hub.RunReadyWork();

        transport.Disconnect();
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(["close:ConnectionLoss"], events);
    }
}
