using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;
using Typeport.Duplex.TestSupport.Vault.Client;

namespace Typeport.Duplex.Tests;

public class HandshakeTests
{
    [Fact]
    public void should_open_with_its_version_and_payload()
    {
        var fixture = new ClientSetup();
        fixture.driver.RandomBytes[12] = 5;
        fixture.CreateMember();
        Assert.Empty(fixture.driver.SentBatches);
        fixture.hub.RunReadyWork();

        var fingerprint = Login.Definition.GetVersion(0)!.Fingerprint;
        Assert.Equal(
            [
                $"Open(id 5, core {EndpointRegistration.CoreVersion}, protocol 1.0, fingerprint {fingerprint}, payload 036164610374306b)",
            ],
            fixture.driver.ReadFrames()
        );
        Assert.Equal(1, fixture.driver.IdentityCount);
    }

    [Fact]
    public void should_ignore_replies_to_another_open()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        fixture.hub.RunReadyWork();
        var ack = ClientSetup.CreateAck(Calculation.Definition);
        ack.Id = 7;

        fixture.Receive(Calculation.Definition, ack);
        fixture.Receive(
            Calculation.Definition,
            new Control(FrameKind.Refuse) { Id = 7, Reason = ErrorCode.Busy }
        );
        fixture.hub.RunReadyWork();

        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        Assert.Empty(fixture.events);
    }

    [Fact]
    public void should_open_again_when_the_provider_listens_until_it_is_active()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());

        fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));
        fixture.hub.RunReadyWork();

        Assert.Equal(1u, channel.Connection);
        Assert.Equal(0, fixture.CountOpens());
        Assert.Equal(1, fixture.driver.IdentityCount);
    }

    [Fact]
    public void should_time_out_once_too_many_checks_go_unanswered()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser(HealthCheck.Default);
        fixture.hub.RunReadyWork();
        for (var check = 0; check < 3; check++)
        {
            fixture.now += HealthCheck.Default.Interval;
            fixture.hub.RunReadyWork();
        }
        Assert.Null(channel.CloseReason);
        Assert.Equal(4, fixture.CountOpens());

        fixture.now += HealthCheck.Default.Interval;
        fixture.hub.RunReadyWork();

        Assert.Equal(["close:Timeout"], fixture.events);
        Assert.Empty(fixture.driver.ReadFrames());
        fixture.now += HealthCheck.Default.Interval;
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_send_one_blocked_open_when_capacity_returns_without_health_checks()
    {
        var fixture = new ClientSetup();
        fixture.CreateUser();
        fixture.driver.QueuedBytes = ClientSetup.FullQueue;
        fixture.hub.RunReadyWork();
        for (var count = 0; count < 3; count++)
            fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));
        fixture.hub.RunReadyWork();
        Assert.Empty(fixture.driver.SentBatches);

        fixture.driver.QueuedBytes = 0;
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(1, fixture.CountOpens());
        fixture.now += ClientSetup.RetryMilliseconds;
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_drop_the_scheduled_open_when_a_listen_repeats_it_first()
    {
        var fixture = new ClientSetup();
        fixture.CreateUser();
        fixture.driver.QueuedBytes = ClientSetup.FullQueue;
        fixture.hub.RunReadyWork();
        fixture.driver.QueuedBytes = 0;

        fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(0, fixture.CountOpens());
    }

    [Fact]
    public async Task should_reject_construction_on_another_thread()
    {
        var fixture = new ClientSetup();
        await Assert.ThrowsAsync<InvalidOperationException>(() =>
            Task.Factory.StartNew(
                () => fixture.CreateUser(),
                TestContext.Current.CancellationToken,
                TaskCreationOptions.LongRunning,
                TaskScheduler.Default
            )
        );

        Assert.Equal(0, fixture.driver.IdentityCount);
        Assert.Null(
            fixture.transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Client)
        );
    }

    [Fact]
    public void should_postpone_the_open_a_listen_requests_during_submission()
    {
        var fixture = new ClientSetup();
        fixture.CreateUser();
        fixture.driver.OnCapacity = () =>
            fixture.Receive(Calculation.Definition, new Control(FrameKind.Listen));

        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(1, fixture.CountOpens());
    }

    [Fact]
    public void should_activate_once_if_the_peer_acknowledges_during_submission()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        fixture.driver.OnSend = () =>
        {
            fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
            fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        };

        fixture.hub.RunReadyWork();
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(1u, channel.Connection);
        Assert.Equal(["ack:1"], fixture.events);
        Assert.Equal(1, fixture.CountOpens());
    }

    [Fact]
    public void should_send_queued_messages_after_the_ack()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        channel.Send(new Log("early"));
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.CountOpens());

        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        fixture.hub.RunReadyWork();

        Assert.StartsWith(
            $"Message(type {Log.MessageType.Id}, id none,",
            Assert.Single(fixture.driver.ReadFrames())
        );
    }

    [Fact]
    public void should_send_queued_messages_if_an_open_was_still_blocked()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        channel.Send(new Log("early"));
        fixture.driver.QueuedBytes = ClientSetup.FullQueue;
        fixture.hub.RunReadyWork();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        Assert.Equal(1u, channel.Connection);

        fixture.driver.QueuedBytes = 0;
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.StartsWith("Message(", Assert.Single(fixture.driver.ReadFrames()));
    }

    [Fact]
    public void should_leave_nothing_registered_if_entropy_fails()
    {
        var fixture = new ClientSetup();
        fixture.driver.OnRandom = () => throw new InvalidOperationException("entropy");

        Assert.Throws<InvalidOperationException>(() => fixture.CreateUser());
        fixture.CreateUser();
        fixture.hub.RunReadyWork();

        Assert.Equal(1, fixture.CountOpens());
    }

    [Fact]
    public void should_reject_a_codec_without_a_payload_before_registering()
    {
        var fixture = new ClientSetup();
        Assert.Throws<ArgumentException>(() =>
            fixture.CreateMember(new MarkerPayloadCodec { UnsupportedName = "Login.Refusal" })
        );
        Assert.Equal(0, fixture.driver.IdentityCount);
        fixture.CreateMember(new MarkerPayloadCodec());
        fixture.hub.RunReadyWork();

        Assert.EndsWith("payload a5036164610374306b)", Assert.Single(fixture.driver.ReadFrames()));
    }

    [Fact]
    public void should_close_quietly_during_handshake()
    {
        var fixture = new ClientSetup();
        var channel = fixture.CreateUser();
        channel.Send(new Log("early"));
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();

        channel.Close();
        fixture.Receive(Calculation.Definition, ClientSetup.CreateAck(Calculation.Definition));
        fixture.now += ClientSetup.RetryMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(["close:ClosedChannel"], fixture.events);
        Assert.Empty(fixture.driver.ReadFrames());
        Assert.Throws<ChannelException>(() => channel.Send(new Log("late")));
    }

    [Fact]
    public void should_report_an_earlier_disconnect_on_the_startup_turn()
    {
        var fixture = new ClientSetup();
        fixture.transport.Disconnect();
        fixture.driver.OnRandom = () => throw new ObjectDisposedException(nameof(fixture.driver));

        var channel = fixture.CreateMember();
        Assert.Null(channel.CloseReason);
        Assert.Empty(fixture.events);
        Assert.Equal(
            ChannelExceptionKind.Unavailable,
            Assert.Throws<ChannelException>(() => channel.GetSession()).Kind
        );

        fixture.hub.RunReadyWork();
        Assert.Equal(["close:ConnectionLoss"], fixture.events);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Empty(fixture.driver.SentBatches);
        Assert.Equal(0, fixture.driver.IdentityCount);
        Assert.True(fixture.transport.Endpoints.IsEmpty);
    }

    [Fact]
    public async Task should_release_a_disconnected_channel_during_hub_shutdown()
    {
        var fixture = new ClientSetup();
        fixture.transport.Disconnect();
        fixture.CreateUser();

        await fixture.hub.StopAsync(() => { });

        Assert.Equal(["close:ConnectionLoss"], fixture.events);
        Assert.True(fixture.transport.Endpoints.IsEmpty);
    }

    [Fact]
    public void should_report_a_disconnect_during_open_preparation_on_the_startup_turn()
    {
        var fixture = new ClientSetup();
        fixture.driver.OnRandom = fixture.transport.Disconnect;
        var channel = fixture.CreateUser();
        Assert.Empty(fixture.events);

        fixture.hub.RunReadyWork();
        Assert.Equal(["close:ConnectionLoss"], fixture.events);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Empty(fixture.driver.SentBatches);
        Assert.True(fixture.transport.Endpoints.IsEmpty);
    }

    [Fact]
    public void should_report_a_disconnect_during_the_security_check_to_the_subscriber()
    {
        var fixture = new ClientSetup();
        var security = new RecordSecurity(level: SecurityLevel.Authentication);
        var peerDriver = new QueuingDriver();
        var peer = new Transport(fixture.hub, peerDriver, security);
        security.OnLevel = peer.Disconnect;
        var channel = new AskerChannel(peer);
        channel.OnClose += reason => fixture.events.Add($"close:{reason}");

        fixture.hub.RunReadyWork();

        Assert.Equal(["close:ConnectionLoss"], fixture.events);
        Assert.Empty(peerDriver.SentBatches);
    }

    [Fact]
    public void should_not_open_on_an_insecure_transport()
    {
        var fixture = new ClientSetup();
        var channel = new AskerChannel(fixture.transport);

        fixture.hub.RunReadyWork();

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.Empty(fixture.driver.SentBatches);
    }
}
