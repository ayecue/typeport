using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

public class DecisionTests
{
    [Fact]
    public void should_acknowledge_with_the_payload_of_an_acceptance()
    {
        var fixture = new DecisionSetup();
        var router = new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) };
        var service = fixture.CreateService(router);

        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));

        Assert.Equal(1u, service.Connection);
        Assert.Equal([DecisionSetup.DescribeAck(3)], fixture.TakeFrames());
        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));
        Assert.Equal([DecisionSetup.DescribeAck(3)], fixture.TakeFrames());
        Assert.Equal(1, router.OpenCount);
    }

    [Fact]
    public void should_refuse_with_the_payload_of_a_denial_and_decide_the_next_open()
    {
        var fixture = new DecisionSetup();
        var decisions = new Queue<HandshakeDecision<Session, Denial>>([
            HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken),
            DecisionSetup.acceptance,
        ]);
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(decisions.Dequeue()) }
        );

        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Equal([DecisionSetup.DescribeRefusal(ErrorCode.Denial, "01")], fixture.TakeFrames());
        Assert.Null(service.Connection);
        Assert.Equal(0, fixture.driver.IdentityCount);
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Equal([DecisionSetup.DescribeAck()], fixture.TakeFrames());
    }

    [Fact]
    public void should_refuse_every_open_nothing_handles()
    {
        var fixture = new DecisionSetup();
        fixture.CreateService(new ServiceRouter());

        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.UnhandledMessage)],
            fixture.TakeFrames()
        );
    }

    [Fact]
    public void should_refuse_if_the_handler_throws()
    {
        var fixture = new DecisionSetup();
        fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => throw new ApplicationException("secret") }
        );

        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.HandlerFailure)],
            fixture.TakeFrames()
        );
    }

    [Fact]
    public void should_refuse_if_the_handler_fails_on_another_thread()
    {
        var fixture = new DecisionSetup();
        var decision = new TaskCompletionSource<HandshakeDecision<Session, Denial>>();
        fixture.CreateService(new DecisionRouter { OnHandshake = (_, _) => new(decision.Task) });
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        var thread = new Thread(() => decision.SetException(new ApplicationException("secret")));
        thread.Start();
        thread.Join();
        Assert.Empty(fixture.driver.SentBatches);

        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.HandlerFailure)],
            fixture.TakeFrames()
        );
    }

    [Fact]
    public void should_refuse_with_the_code_of_a_channel_exception()
    {
        var fixture = new DecisionSetup();
        fixture.CreateService(
            new DecisionRouter
            {
                OnHandshake = (_, _) => throw ChannelException.CreateRejection(ErrorCode.Busy),
            }
        );

        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Equal([DecisionSetup.DescribeRefusal(ErrorCode.Busy)], fixture.TakeFrames());
    }

    [Fact]
    public void should_refuse_if_the_handler_returns_nothing_usable()
    {
        var fixture = new DecisionSetup();
        var results = new Queue<HandshakeDecision<Session, Denial>?>([
            null,
            HandshakeDecision<Session, Denial>.Accept(null!),
        ]);
        fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(results.Dequeue()!) }
        );

        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.HandlerFailure)],
            fixture.TakeFrames()
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.MalformedMessage)],
            fixture.TakeFrames()
        );
    }

    [Theory]
    [InlineData("")]
    [InlineData("05")]
    [InlineData("036164610374306b00")]
    public void should_refuse_a_malformed_payload_without_deciding(string payload)
    {
        var fixture = new DecisionSetup();
        var router = new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) };
        fixture.CreateService(router);

        fixture.transport.Receive(DecisionSetup.EncodeOpen(0, payload));

        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.MalformedMessage)],
            fixture.TakeFrames()
        );
        Assert.Equal(0, router.OpenCount);
    }

    [Fact]
    public void should_keep_one_decision_pending_and_apply_it_on_the_hub()
    {
        var fixture = new DecisionSetup();
        var decision = new TaskCompletionSource<HandshakeDecision<Session, Denial>>();
        var router = new DecisionRouter { OnHandshake = (_, _) => new(decision.Task) };
        var service = fixture.CreateService(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));
        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));
        fixture.transport.Receive(DecisionSetup.EncodeOpen(4));
        Assert.Empty(fixture.TakeFrames());

        decision.SetResult(DecisionSetup.acceptance);
        Assert.Null(service.Connection);

        Assert.Equal([DecisionSetup.DescribeAck(3)], fixture.TakeFrames());
        Assert.Equal(1u, service.Connection);
        Assert.Equal(1, router.OpenCount);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_cancel_a_decision_and_ignore_its_result_once_the_channel_ends(
        bool disconnects
    )
    {
        var fixture = new DecisionSetup();
        var decision = new TaskCompletionSource<HandshakeDecision<Session, Denial>>();
        var token = CancellationToken.None;
        var service = fixture.CreateService(
            new DecisionRouter
            {
                OnHandshake = (_, cancellation) =>
                {
                    token = cancellation;
                    return new(decision.Task);
                },
            }
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.False(token.IsCancellationRequested);

        if (disconnects)
            fixture.transport.Disconnect();
        else
            service.Close();
        Assert.True(token.IsCancellationRequested);
        decision.SetResult(DecisionSetup.acceptance);

        Assert.Empty(fixture.TakeFrames());
        Assert.Null(service.Connection);
        Assert.Equal(0, fixture.driver.IdentityCount);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_hold_a_decided_reply_until_capacity_returns(bool accepts)
    {
        var fixture = new DecisionSetup();
        var router = new DecisionRouter
        {
            OnHandshake = (_, _) =>
                new(
                    accepts
                        ? DecisionSetup.acceptance
                        : HandshakeDecision<Session, Denial>.Refuse(Denial.UnknownUser)
                ),
        };
        fixture.CreateService(router);
        fixture.driver.QueuedBytes = 16 << 20;
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Empty(fixture.TakeFrames());

        fixture.driver.QueuedBytes = 0;
        fixture.now += 10;

        Assert.Equal(
            [
                accepts
                    ? DecisionSetup.DescribeAck()
                    : DecisionSetup.DescribeRefusal(ErrorCode.Denial, "00"),
            ],
            fixture.TakeFrames()
        );
        Assert.Equal(1, router.OpenCount);
        fixture.now += 10;
        Assert.Empty(fixture.TakeFrames());
    }

    [Fact]
    public void should_decide_an_open_that_arrives_while_a_refusal_is_sent()
    {
        var fixture = new DecisionSetup();
        var count = 0;
        var service = fixture.CreateService(
            new DecisionRouter
            {
                OnHandshake = (_, _) =>
                    new(
                        count++ == 0
                            ? HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken)
                            : DecisionSetup.acceptance
                    ),
            }
        );
        fixture.driver.OnSend = () => fixture.transport.Receive(DecisionSetup.EncodeOpen(0));

        fixture.transport.Receive(DecisionSetup.EncodeOpen(0));

        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.Denial, "01"), DecisionSetup.DescribeAck()],
            fixture.TakeFrames()
        );
        Assert.Equal(1u, service.Connection);
    }

    [Fact]
    public void should_decide_an_open_the_flush_of_a_refusal_delivers()
    {
        var fixture = new DecisionSetup();
        var decisions = new Queue<HandshakeDecision<Session, Denial>>([
            HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken),
            DecisionSetup.acceptance,
        ]);
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(decisions.Dequeue()) }
        );
        ProviderSetup.FillFlushBuffer(fixture.hub, fixture.transport, fixture.driver);
        fixture.driver.OnSend = () => fixture.transport.Receive(DecisionSetup.EncodeOpen());

        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Single(fixture.driver.SentBatches);
        fixture.hub.RunReadyWork();

        Assert.Equal(1u, service.Connection);
        Assert.Empty(decisions);
        Assert.Equal("Ack", fixture.driver.ReadFrames()[^1]);
    }

    [Fact]
    public void should_drop_a_decision_made_after_the_hub_starts_to_stop()
    {
        var fixture = new DecisionSetup();
        var decision = new TaskCompletionSource<HandshakeDecision<Session, Denial>>();
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(decision.Task) }
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        fixture.hub.Stop();
        decision.SetResult(DecisionSetup.acceptance);

        Assert.Empty(fixture.TakeFrames());
        Assert.Null(service.Connection);
    }

    [Fact]
    public void should_ignore_a_payload_whose_codec_closes_the_channel()
    {
        var fixture = new DecisionSetup();
        var codec = new MarkerPayloadCodec();
        var router = new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) };
        var service = fixture.CreateService(router, codec);
        codec.OnDecode = () => service.Close();

        fixture.transport.Receive(DecisionSetup.EncodeOpen(0, "a5036164610374306b"));

        Assert.Empty(fixture.TakeFrames());
        Assert.Equal(0, router.OpenCount);
    }

    [Fact]
    public void should_reject_a_codec_without_a_payload_before_registering()
    {
        var fixture = new DecisionSetup();
        Assert.Throws<ArgumentException>(() =>
            fixture.CreateService(
                new ServiceRouter(),
                new MarkerPayloadCodec { UnsupportedName = "Login.Ack" }
            )
        );

        fixture.CreateService(new ServiceRouter());
        Assert.NotNull(fixture.transport.Endpoints.Find(Login.Definition.ChannelId, Role.Provider));
    }
}
