using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

public class DecisionTests : DecisionSetup
{
    [Fact]
    public void should_acknowledge_with_the_payload_of_an_acceptance()
    {
        var router = new DecisionRouter { OnOpen = (_, _) => new(acceptance) };
        var service = CreateService(router);

        transport.Receive(EncodeOpen(3));

        Assert.Equal(1u, service.Connection);
        Assert.Equal([DescribeAck(3)], TakeFrames());
        transport.Receive(EncodeOpen(3));
        Assert.Equal([DescribeAck(3)], TakeFrames());
        Assert.Equal(1, router.OpenCount);
    }

    [Fact]
    public void should_refuse_with_the_payload_of_a_denial_and_decide_the_next_open()
    {
        var decisions = new Queue<OpenDecision<Session, Denial>>([
            OpenDecision<Session, Denial>.Refuse(Denial.WrongToken),
            acceptance,
        ]);
        var service = CreateService(
            new DecisionRouter { OnOpen = (_, _) => new(decisions.Dequeue()) }
        );

        transport.Receive(EncodeOpen());
        Assert.Equal([DescribeRefusal(ErrorCode.Denial, "01")], TakeFrames());
        Assert.Null(service.Connection);
        Assert.Equal(0, driver.IdentityCount);
        transport.Receive(EncodeOpen());

        Assert.Equal([DescribeAck()], TakeFrames());
    }

    [Fact]
    public void should_refuse_every_open_nothing_handles()
    {
        CreateService(new ServiceRouter());

        transport.Receive(EncodeOpen());

        Assert.Equal([DescribeRefusal(ErrorCode.UnhandledMessage)], TakeFrames());
    }

    [Fact]
    public void should_refuse_if_the_handler_throws()
    {
        CreateService(
            new DecisionRouter { OnOpen = (_, _) => throw new ApplicationException("secret") }
        );

        transport.Receive(EncodeOpen());

        Assert.Equal([DescribeRefusal(ErrorCode.HandlerFailure)], TakeFrames());
    }

    [Fact]
    public void should_refuse_if_the_handler_fails_on_another_thread()
    {
        var decision = new TaskCompletionSource<OpenDecision<Session, Denial>>();
        CreateService(new DecisionRouter { OnOpen = (_, _) => new(decision.Task) });
        transport.Receive(EncodeOpen());

        var thread = new Thread(() => decision.SetException(new ApplicationException("secret")));
        thread.Start();
        thread.Join();
        Assert.Empty(driver.SentBatches);

        Assert.Equal([DescribeRefusal(ErrorCode.HandlerFailure)], TakeFrames());
    }

    [Fact]
    public void should_refuse_with_the_code_of_a_channel_exception()
    {
        CreateService(
            new DecisionRouter
            {
                OnOpen = (_, _) => throw ChannelException.CreateRejection(ErrorCode.Busy),
            }
        );

        transport.Receive(EncodeOpen());

        Assert.Equal([DescribeRefusal(ErrorCode.Busy)], TakeFrames());
    }

    [Fact]
    public void should_refuse_if_the_handler_returns_nothing_usable()
    {
        var results = new Queue<OpenDecision<Session, Denial>?>([
            null,
            OpenDecision<Session, Denial>.Accept(null!),
        ]);
        CreateService(new DecisionRouter { OnOpen = (_, _) => new(results.Dequeue()!) });

        transport.Receive(EncodeOpen());
        Assert.Equal([DescribeRefusal(ErrorCode.HandlerFailure)], TakeFrames());
        transport.Receive(EncodeOpen());
        Assert.Equal([DescribeRefusal(ErrorCode.MalformedMessage)], TakeFrames());
    }

    [Theory]
    [InlineData("")]
    [InlineData("05")]
    [InlineData("036164610374306b00")]
    public void should_refuse_a_malformed_payload_without_deciding(string payload)
    {
        var router = new DecisionRouter { OnOpen = (_, _) => new(acceptance) };
        CreateService(router);

        transport.Receive(EncodeOpen(0, payload));

        Assert.Equal([DescribeRefusal(ErrorCode.MalformedMessage)], TakeFrames());
        Assert.Equal(0, router.OpenCount);
    }

    [Fact]
    public void should_keep_one_decision_pending_and_apply_it_on_the_hub()
    {
        var decision = new TaskCompletionSource<OpenDecision<Session, Denial>>();
        var router = new DecisionRouter { OnOpen = (_, _) => new(decision.Task) };
        var service = CreateService(router);
        transport.Receive(EncodeOpen(3));
        transport.Receive(EncodeOpen(3));
        transport.Receive(EncodeOpen(4));
        Assert.Empty(TakeFrames());

        decision.SetResult(acceptance);
        Assert.Null(service.Connection);

        Assert.Equal([DescribeAck(3)], TakeFrames());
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
        var decision = new TaskCompletionSource<OpenDecision<Session, Denial>>();
        var token = CancellationToken.None;
        var service = CreateService(
            new DecisionRouter
            {
                OnOpen = (_, cancellation) =>
                {
                    token = cancellation;
                    return new(decision.Task);
                },
            }
        );
        transport.Receive(EncodeOpen());
        Assert.False(token.IsCancellationRequested);

        if (disconnects)
            transport.Disconnect();
        else
            service.Close();
        Assert.True(token.IsCancellationRequested);
        decision.SetResult(acceptance);

        Assert.Empty(TakeFrames());
        Assert.Null(service.Connection);
        Assert.Equal(0, driver.IdentityCount);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_hold_a_decided_reply_until_capacity_returns(bool accepts)
    {
        var router = new DecisionRouter
        {
            OnOpen = (_, _) =>
                new(
                    accepts ? acceptance : OpenDecision<Session, Denial>.Refuse(Denial.UnknownUser)
                ),
        };
        CreateService(router);
        driver.QueuedBytes = 16 << 20;
        transport.Receive(EncodeOpen());
        transport.Receive(EncodeOpen());
        Assert.Empty(TakeFrames());

        driver.QueuedBytes = 0;
        now += 10;

        Assert.Equal(
            [accepts ? DescribeAck() : DescribeRefusal(ErrorCode.Denial, "00")],
            TakeFrames()
        );
        Assert.Equal(1, router.OpenCount);
        now += 10;
        Assert.Empty(TakeFrames());
    }

    [Fact]
    public void should_decide_an_open_that_arrives_while_a_refusal_is_sent()
    {
        var count = 0;
        var service = CreateService(
            new DecisionRouter
            {
                OnOpen = (_, _) =>
                    new(
                        count++ == 0
                            ? OpenDecision<Session, Denial>.Refuse(Denial.WrongToken)
                            : acceptance
                    ),
            }
        );
        driver.OnSend = () => transport.Receive(EncodeOpen(0));

        transport.Receive(EncodeOpen(0));

        Assert.Equal([DescribeRefusal(ErrorCode.Denial, "01"), DescribeAck()], TakeFrames());
        Assert.Equal(1u, service.Connection);
    }

    [Fact]
    public void should_decide_an_open_the_flush_of_a_refusal_delivers()
    {
        var decisions = new Queue<OpenDecision<Session, Denial>>([
            OpenDecision<Session, Denial>.Refuse(Denial.WrongToken),
            acceptance,
        ]);
        var service = CreateService(
            new DecisionRouter { OnOpen = (_, _) => new(decisions.Dequeue()) }
        );
        ProviderSetup.FillFlushBuffer(hub, transport, driver);
        driver.OnSend = () => transport.Receive(EncodeOpen());

        transport.Receive(EncodeOpen());
        Assert.Single(driver.SentBatches);
        hub.RunReadyWork();

        Assert.Equal(1u, service.Connection);
        Assert.Empty(decisions);
        Assert.Equal("Ack", driver.ReadFrames()[^1]);
    }

    [Fact]
    public void should_drop_a_decision_made_after_the_hub_starts_to_stop()
    {
        var decision = new TaskCompletionSource<OpenDecision<Session, Denial>>();
        var service = CreateService(new DecisionRouter { OnOpen = (_, _) => new(decision.Task) });
        transport.Receive(EncodeOpen());

        hub.Stop();
        decision.SetResult(acceptance);

        Assert.Empty(TakeFrames());
        Assert.Null(service.Connection);
    }

    [Fact]
    public void should_ignore_a_payload_whose_codec_closes_the_channel()
    {
        var codec = new MarkerPayloadCodec();
        var router = new DecisionRouter { OnOpen = (_, _) => new(acceptance) };
        var service = CreateService(router, codec);
        codec.OnDecode = () => service.Close();

        transport.Receive(EncodeOpen(0, "a5036164610374306b"));

        Assert.Empty(TakeFrames());
        Assert.Equal(0, router.OpenCount);
    }

    [Fact]
    public void should_reject_a_codec_without_a_payload_before_registering()
    {
        Assert.Throws<ArgumentException>(() =>
            CreateService(
                new ServiceRouter(),
                new MarkerPayloadCodec { UnsupportedName = "Login.Ack" }
            )
        );

        CreateService(new ServiceRouter());
        Assert.NotNull(transport.Endpoints.Find(Login.Definition.ChannelId, Role.Provider));
    }
}
