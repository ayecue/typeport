using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;
using Typeport.Duplex.TestSupport.Vault.Client;

namespace Typeport.Duplex.Tests;

public class OpeningTests : ClientSetup
{
    [Fact]
    public void should_open_with_its_version_and_payload()
    {
        driver.RandomBytes[12] = 5;
        CreateMember();
        Assert.Empty(driver.SentBatches);
        hub.RunReadyWork();

        var fingerprint = Login.Definition.GetVersion(0)!.Fingerprint;
        Assert.Equal(
            [
                $"Open(id 5, core 1.0, protocol 1.0, fingerprint {fingerprint}, payload 036164610374306b)",
            ],
            driver.ReadFrames()
        );
        Assert.Equal(1, driver.IdentityCount);
    }

    [Fact]
    public void should_ignore_replies_to_another_open()
    {
        var channel = CreateUser();
        hub.RunReadyWork();
        var ack = CreateAck(Calculation.Definition);
        ack.Id = 7;

        Receive(Calculation.Definition, ack);
        Receive(
            Calculation.Definition,
            new Control(FrameKind.Refuse) { Id = 7, Reason = ErrorCode.Busy }
        );
        hub.RunReadyWork();

        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        Assert.Empty(events);
    }

    [Fact]
    public void should_open_again_when_the_provider_listens_until_it_is_active()
    {
        var channel = CreateUser();
        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());

        Receive(Calculation.Definition, new Control(FrameKind.Listen));
        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        Receive(Calculation.Definition, new Control(FrameKind.Listen));
        hub.RunReadyWork();

        Assert.Equal(1u, channel.Connection);
        Assert.Equal(0, CountOpens());
        Assert.Equal(1, driver.IdentityCount);
    }

    [Fact]
    public void should_time_out_once_too_many_checks_go_unanswered()
    {
        var channel = CreateUser(HealthCheck.Default);
        hub.RunReadyWork();
        for (var check = 0; check < 3; check++)
        {
            now += HealthCheck.Default.Interval;
            hub.RunReadyWork();
        }
        Assert.Null(channel.CloseReason);
        Assert.Equal(4, CountOpens());

        now += HealthCheck.Default.Interval;
        hub.RunReadyWork();

        Assert.Equal(["close:Timeout"], events);
        Assert.Empty(driver.ReadFrames());
        now += HealthCheck.Default.Interval;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_send_one_blocked_open_when_capacity_returns_without_health_checks()
    {
        CreateUser();
        driver.QueuedBytes = FullQueue;
        hub.RunReadyWork();
        for (var count = 0; count < 3; count++)
            Receive(Calculation.Definition, new Control(FrameKind.Listen));
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);

        driver.QueuedBytes = 0;
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(1, CountOpens());
        now += RetryMilliseconds;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_drop_the_scheduled_open_when_a_listen_repeats_it_first()
    {
        CreateUser();
        driver.QueuedBytes = FullQueue;
        hub.RunReadyWork();
        driver.QueuedBytes = 0;

        Receive(Calculation.Definition, new Control(FrameKind.Listen));
        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(0, CountOpens());
    }

    [Fact]
    public async Task should_reject_construction_on_another_thread()
    {
        await Assert.ThrowsAsync<InvalidOperationException>(() =>
            Task.Factory.StartNew(
                () => CreateUser(),
                TestContext.Current.CancellationToken,
                TaskCreationOptions.LongRunning,
                TaskScheduler.Default
            )
        );

        Assert.Equal(0, driver.IdentityCount);
        Assert.Null(transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Client));
    }

    [Fact]
    public void should_postpone_the_open_a_listen_requests_during_submission()
    {
        CreateUser();
        driver.OnCapacity = () => Receive(Calculation.Definition, new Control(FrameKind.Listen));

        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(1, CountOpens());
    }

    [Fact]
    public void should_activate_once_if_the_peer_acknowledges_during_submission()
    {
        var channel = CreateUser();
        driver.OnSend = () =>
        {
            Receive(Calculation.Definition, CreateAck(Calculation.Definition));
            Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        };

        hub.RunReadyWork();
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(1u, channel.Connection);
        Assert.Equal(["ack:1"], events);
        Assert.Equal(1, CountOpens());
    }

    [Fact]
    public void should_send_queued_messages_after_the_ack()
    {
        var channel = CreateUser();
        channel.Send(new Log("early"));
        hub.RunReadyWork();
        Assert.Equal(1, CountOpens());

        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        hub.RunReadyWork();

        Assert.StartsWith(
            $"Message(type {Log.MessageType.Id}, id none,",
            Assert.Single(driver.ReadFrames())
        );
    }

    [Fact]
    public void should_send_queued_messages_if_an_open_was_still_blocked()
    {
        var channel = CreateUser();
        channel.Send(new Log("early"));
        driver.QueuedBytes = FullQueue;
        hub.RunReadyWork();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        Assert.Equal(1u, channel.Connection);

        driver.QueuedBytes = 0;
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.StartsWith("Message(", Assert.Single(driver.ReadFrames()));
    }

    [Fact]
    public void should_leave_nothing_registered_if_entropy_fails()
    {
        driver.OnRandom = () => throw new InvalidOperationException("entropy");

        Assert.Throws<InvalidOperationException>(() => CreateUser());
        CreateUser();
        hub.RunReadyWork();

        Assert.Equal(1, CountOpens());
    }

    [Fact]
    public void should_reject_a_codec_without_a_payload_before_registering()
    {
        Assert.Throws<ArgumentException>(() =>
            CreateMember(new MarkerPayloadCodec { UnsupportedName = "Login.Refusal" })
        );
        Assert.Equal(0, driver.IdentityCount);
        CreateMember(new MarkerPayloadCodec());
        hub.RunReadyWork();

        Assert.EndsWith("payload a5036164610374306b)", Assert.Single(driver.ReadFrames()));
    }

    [Fact]
    public void should_close_quietly_while_opening()
    {
        var channel = CreateUser();
        channel.Send(new Log("early"));
        hub.RunReadyWork();
        driver.ReadFrames();

        channel.Close();
        Receive(Calculation.Definition, CreateAck(Calculation.Definition));
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(["close:ClosedChannel"], events);
        Assert.Empty(driver.ReadFrames());
        Assert.Throws<ChannelException>(() => channel.Send(new Log("late")));
    }

    [Fact]
    public void should_report_an_earlier_disconnect_on_the_startup_turn()
    {
        transport.Disconnect();
        driver.OnRandom = () => throw new ObjectDisposedException(nameof(driver));

        var channel = CreateMember();
        Assert.Null(channel.CloseReason);
        Assert.Empty(events);
        Assert.Equal(
            ChannelExceptionKind.Unavailable,
            Assert.Throws<ChannelException>(() => channel.GetSession()).Kind
        );

        hub.RunReadyWork();
        Assert.Equal(["close:ConnectionLoss"], events);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Empty(driver.SentBatches);
        Assert.Equal(0, driver.IdentityCount);
        Assert.True(transport.Endpoints.IsEmpty);
    }

    [Fact]
    public async Task should_release_a_disconnected_channel_during_hub_shutdown()
    {
        transport.Disconnect();
        CreateUser();

        await hub.StopAsync(() => { });

        Assert.Equal(["close:ConnectionLoss"], events);
        Assert.True(transport.Endpoints.IsEmpty);
    }

    [Fact]
    public void should_report_a_disconnect_during_open_preparation_on_the_startup_turn()
    {
        driver.OnRandom = transport.Disconnect;
        var channel = CreateUser();
        Assert.Empty(events);

        hub.RunReadyWork();
        Assert.Equal(["close:ConnectionLoss"], events);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Empty(driver.SentBatches);
        Assert.True(transport.Endpoints.IsEmpty);
    }

    [Fact]
    public void should_report_a_disconnect_during_the_security_check_to_the_subscriber()
    {
        var security = new RecordSecurity(level: SecurityLevel.Authentication);
        var peerDriver = new QueuingDriver();
        var peer = new Transport(hub, peerDriver, security);
        security.OnLevel = peer.Disconnect;
        var channel = new AskerChannel(peer);
        channel.OnClose += reason => events.Add($"close:{reason}");

        hub.RunReadyWork();

        Assert.Equal(["close:ConnectionLoss"], events);
        Assert.Empty(peerDriver.SentBatches);
    }

    [Fact]
    public void should_not_open_on_an_insecure_transport()
    {
        var channel = new AskerChannel(transport);

        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.Empty(driver.SentBatches);
    }
}
