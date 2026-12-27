using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Login.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DecisionCancellationTests
{
    [Theory]
    [InlineData("Close")]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_finish_the_end_before_surfacing_a_cancellation_error(string path)
    {
        var fixture = new CancellationSetup();
        var failure = new InvalidOperationException("application");
        var router = new PendingRouter(() => throw failure);
        var channel = fixture.CreateChannel(router);
        fixture.transport.OnShutdown += () => fixture.names.Add("shutdown");
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Same(failure, Record.Exception(() => fixture.End(channel, path)));

        var reason = path == "Disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.True(router.Cancellation.IsCancellationRequested);
        Assert.Equal(reason, channel.CloseReason);
        Assert.False(fixture.IsAttached(Login.Definition));
        router.Complete(DecisionSetup.acceptance);
        Assert.Empty(fixture.TakeFrames());
        Assert.Equal([$"close:{reason}", "shutdown"], fixture.names);
        Assert.Null(channel.Connection);
        Assert.Equal(0, fixture.driver.IdentityCount);
        fixture.End(channel, path);
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Equal(2, fixture.names.Count);
    }

    [Theory]
    [InlineData("CloseAll", true)]
    [InlineData("CloseAll", false)]
    [InlineData("Disconnect", true)]
    [InlineData("Disconnect", false)]
    public void should_end_an_active_sibling_despite_a_cancellation_error(string path, bool first)
    {
        var fixture = new CancellationSetup();
        var failure = new TimeoutException("application");
        var router = new PendingRouter(() => throw failure);
        var channel = first ? fixture.CreateChannel(router) : null;
        var sibling = ProviderSetup.CreateChannel(fixture.transport, []);
        sibling.OnEnd += reason => fixture.names.Add($"end:{reason}");
        sibling.OnClose += reason => fixture.names.Add($"sibling:{reason}");
        channel ??= fixture.CreateChannel(router);
        fixture.hub.RunReadyWork();
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.TakeFrames();

        Assert.Same(failure, Record.Exception(() => fixture.End(channel, path)));

        var disconnects = path == "Disconnect";
        var reason = disconnects ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.Equal(reason, sibling.CloseReason);
        Assert.Null(sibling.Connection);
        Assert.False(fixture.IsAttached(Login.Definition));
        Assert.False(fixture.IsAttached(Calculation.Definition));
        string[] ends = [$"end:{reason}", $"sibling:{reason}"];
        Assert.Equal(
            first ? [$"close:{reason}", .. ends] : [.. ends, $"close:{reason}"],
            fixture.names
        );
        Assert.True(fixture.transport.Writer.IsIdle());
        Assert.Equal(disconnects ? 0 : 1, fixture.driver.SentBatches.Count);
        Assert.Equal(disconnects ? [] : [$"Close({reason})"], fixture.TakeFrames());
    }

    [Theory]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_aggregate_the_cancellation_errors_of_siblings(string path)
    {
        var fixture = new CancellationSetup();
        Exception[] failures = [new ApplicationException("first"), new TimeoutException("second")];
        var other = CancellationSetup.CreateProtocol(offset: 1);
        var channel = fixture.CreateChannel(new PendingRouter(() => throw failures[0]));
        fixture.CreateChannel(new PendingRouter(() => throw failures[1]), other, "sibling");
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.transport.Receive(CancellationSetup.EncodeOpen(other));

        var error = Assert.Throws<AggregateException>(() => fixture.End(channel, path));

        Assert.Equal(failures, error.InnerExceptions);
        var reason = path == "Disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.Equal([$"close:{reason}", $"sibling:{reason}"], fixture.names);
        Assert.False(fixture.IsAttached(Login.Definition));
        Assert.False(fixture.IsAttached(other));
    }

    [Fact]
    public void should_run_every_cancellation_callback_and_aggregate_their_errors()
    {
        var fixture = new CancellationSetup();
        Exception[] failures = [new ApplicationException("first"), new TimeoutException("second")];
        var channel = fixture.CreateChannel(
            new PendingRouter(
                () => throw failures[1],
                () => fixture.names.Add("canceled"),
                () => throw failures[0]
            )
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        var error = Assert.Throws<AggregateException>(() => channel.Close());

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(["canceled", "close:ClosedChannel"], fixture.names);
    }

    [Theory]
    [InlineData("Close")]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_retain_the_cancellation_error_if_a_close_handler_fails(string path)
    {
        var fixture = new CancellationSetup();
        Exception[] failures = [new ApplicationException("cancel"), new TimeoutException("close")];
        var channel = fixture.CreateChannel(new PendingRouter(() => throw failures[0]));
        channel.OnClose += _ => throw failures[1];
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        var error = Assert.Throws<AggregateException>(() => fixture.End(channel, path));

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Single(fixture.names);
        Assert.False(fixture.IsAttached(Login.Definition));
    }

    [Fact]
    public void should_retain_the_cancellation_error_if_a_shutdown_handler_fails()
    {
        var fixture = new CancellationSetup();
        Exception[] failures =
        [
            new ApplicationException("cancel"),
            new TimeoutException("shutdown"),
        ];
        fixture.CreateChannel(new PendingRouter(() => throw failures[0]));
        fixture.transport.OnShutdown += () => throw failures[1];
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        var error = Assert.Throws<AggregateException>(fixture.transport.Disconnect);

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(["close:ConnectionLoss"], fixture.names);
    }

    [Fact]
    public void should_retain_the_cancellation_error_if_a_strategy_fails_to_release()
    {
        var fixture = new CancellationSetup();
        Exception[] failures =
        [
            new ApplicationException("release"),
            new TimeoutException("cancel"),
        ];
        var tracker = new TrackerChannel(
            fixture.transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        fixture.CreateChannel(new PendingRouter(() => throw failures[1]));
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.TakeFrames();
        var strategy = fixture.transport.RegisterStrategy(new CallbackStrategy());
        tracker.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        strategy.OnRelease = () => throw failures[0];

        var error = Assert.Throws<AggregateException>(fixture.transport.Disconnect);

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(["close:ConnectionLoss"], fixture.names);
    }

    [Fact]
    public void should_retain_the_cancellation_error_of_a_sibling_if_the_final_flush_disconnects()
    {
        var fixture = new CancellationSetup();
        Exception[] failures = [new ApplicationException("cancel"), new TimeoutException("close")];
        fixture.CreateChannel(new PendingRouter(() => throw failures[0]));
        var sibling = ProviderSetup.CreateChannel(fixture.transport, []);
        sibling.OnClose += _ => throw failures[1];
        fixture.hub.RunReadyWork();
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.TakeFrames();
        fixture.driver.OnSend = () => throw new IOException();

        var error = Assert.Throws<AggregateException>(() => sibling.Close());

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(ErrorCode.ConnectionLoss, fixture.transport.EndReason);
        Assert.Equal(["close:ConnectionLoss"], fixture.names);
        Assert.False(fixture.IsAttached(Login.Definition));
        Assert.False(fixture.IsAttached(Calculation.Definition));
    }

    [Fact]
    public void should_propagate_a_cancellation_error_during_driver_submission()
    {
        var fixture = new CancellationSetup();
        var failure = new InvalidOperationException("application");
        var channel = fixture.CreateChannel(new PendingRouter(() => throw failure));
        var sibling = ProviderSetup.CreateChannel(fixture.transport, []);
        fixture.hub.RunReadyWork();
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.driver.OnSend = () => channel.Close();

        Assert.Same(
            failure,
            Record.Exception(() =>
            {
                fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
                fixture.hub.RunReadyWork();
            })
        );

        Assert.Null(fixture.transport.EndReason);
        Assert.Equal(1u, sibling.Connection);
        Assert.Equal(["close:ClosedChannel"], fixture.names);
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void should_report_a_cancellation_error_with_the_failure_of_the_reply(
        bool isUnexpected,
        bool waits
    )
    {
        var fixture = new CancellationSetup();
        Exception failure = isUnexpected
            ? new ApplicationException("driver")
            : new TimeoutException("driver");
        var cancellation = new InvalidOperationException("application");
        var router = new PendingRouter(() => throw cancellation);
        var channel = fixture.CreateChannel(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.driver.OnRandom = () => throw failure;
        if (waits)
            fixture.driver.QueuedBytes = 16 << 20;
        router.Complete(DecisionSetup.acceptance);
        if (waits)
        {
            Assert.Empty(fixture.TakeFrames());
            Assert.False(router.Cancellation.IsCancellationRequested);
            fixture.driver.QueuedBytes = 0;
            fixture.now += 10;
        }

        var error = Record.Exception(() => fixture.hub.RunReadyWork());

        if (isUnexpected)
            Assert.Equal(
                [failure, cancellation],
                Assert.IsType<AggregateException>(error).InnerExceptions
            );
        else
            Assert.Same(cancellation, error);
        Assert.True(router.Cancellation.IsCancellationRequested);
        Assert.Null(channel.CloseReason);
        Assert.Empty(fixture.TakeFrames());
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Equal([DecisionSetup.DescribeAck()], fixture.TakeFrames());
        Assert.Equal(2, router.OpenCount);
    }

    [Fact]
    public void should_report_a_cancellation_error_with_the_failure_of_a_refusal()
    {
        var fixture = new CancellationSetup();
        Exception[] failures =
        [
            new ApplicationException("driver"),
            new TimeoutException("application"),
        ];
        var router = new PendingRouter(() => throw failures[1]);
        fixture.CreateChannel(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.driver.OnCapacity = () => throw failures[0];
        router.Complete(HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken));

        var error = Assert.Throws<AggregateException>(() => fixture.hub.RunReadyWork());

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Empty(fixture.TakeFrames());
    }

    [Fact]
    public void should_decide_an_open_a_cancellation_callback_delivers()
    {
        var fixture = new CancellationSetup();
        var router = new PendingRouter(() =>
            fixture.transport.Receive(DecisionSetup.EncodeOpen(4))
        );
        var channel = fixture.CreateChannel(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));
        var first = router.Cancellation;
        fixture.driver.OnRandom = () => throw new TimeoutException();
        router.Complete(DecisionSetup.acceptance);

        Assert.Equal([DecisionSetup.DescribeAck(4)], fixture.TakeFrames());

        Assert.True(first.IsCancellationRequested);
        Assert.False(router.Cancellation.IsCancellationRequested);
        Assert.Equal(1u, channel.Connection);
    }

    [Theory]
    [InlineData("Close")]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_let_a_cancellation_callback_use_its_token_and_end_the_channel(string path)
    {
        var fixture = new CancellationSetup();
        PendingRouter router = null!;
        HandshakeChannel channel = null!;
        router = new PendingRouter(() =>
        {
            var token = router.Cancellation;
            Assert.True(token.WaitHandle.WaitOne(0));
            token.Register(() => fixture.names.Add("inline"));
            channel.Close();
            fixture.transport.CloseAll(ErrorCode.ClosedChannel);
            fixture.transport.Disconnect();
            fixture.names.Add("canceled");
        });
        channel = fixture.CreateChannel(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        fixture.End(channel, path);

        var reason = path == "Disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.Equal(["inline", "canceled", $"close:{reason}"], fixture.names);
        Assert.Equal(ErrorCode.ConnectionLoss, fixture.transport.EndReason);
        Assert.Empty(fixture.TakeFrames());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_never_cancel_a_decision_once_its_reply_is_committed(bool accepts)
    {
        var fixture = new CancellationSetup();
        var router = new PendingRouter(() => fixture.names.Add("canceled"));
        var channel = fixture.CreateChannel(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        router.Complete(
            accepts
                ? DecisionSetup.acceptance
                : HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken)
        );
        Assert.Single(fixture.TakeFrames());

        channel.Close();

        Assert.Equal(["close:ClosedChannel"], fixture.names);
        // Work that a handler started can still use the token.
        Assert.False(router.Cancellation.WaitHandle.WaitOne(0));
        using var linked = CancellationTokenSource.CreateLinkedTokenSource(router.Cancellation);
        Assert.False(linked.IsCancellationRequested);
    }

    [Fact]
    public void should_leave_the_token_of_an_ended_attempt_usable_for_a_late_handler()
    {
        var fixture = new CancellationSetup();
        var router = new PendingRouter();
        var channel = fixture.CreateChannel(router);
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        channel.Close();

        var thread = new Thread(() =>
        {
            if (router.Cancellation.WaitHandle.WaitOne(0))
                router.Cancellation.Register(() => fixture.names.Add("inline"));
            router.Complete(DecisionSetup.acceptance);
        });
        thread.Start();
        thread.Join();

        Assert.Empty(fixture.TakeFrames());
        Assert.Equal(["close:ClosedChannel", "inline"], fixture.names);
        Assert.Null(channel.Connection);
    }

    [Theory]
    [MemberData(
        nameof(CancellationSetup.CreatePayloadSubsets),
        MemberType = typeof(CancellationSetup)
    )]
    public void should_decide_and_cancel_with_any_subset_of_handshake_payloads(
        bool hasOpen,
        bool hasAck,
        bool hasRefusal
    )
    {
        var fixture = new CancellationSetup();
        var protocol = CancellationSetup.CreateProtocol(hasOpen, hasAck, hasRefusal);
        var refused = new PendingRouter(() => fixture.names.Add("canceled"));
        var channel = fixture.CreateChannel(refused, protocol);
        fixture.transport.Receive(CancellationSetup.EncodeOpen(protocol));
        Assert.IsType(hasOpen ? typeof(Credentials) : typeof(Unit), refused.Open);
        refused.Complete(
            hasRefusal
                ? HandshakeDecision<Unit, Denial>.Refuse(Denial.WrongToken)
                : HandshakeDecision<Unit, Unit>.Refuse(default)
        );
        Assert.Equal(
            [DecisionSetup.DescribeRefusal(ErrorCode.Denial, hasRefusal ? "01" : "")],
            fixture.TakeFrames()
        );
        channel.Close();

        var accepted = new PendingRouter(() => fixture.names.Add("canceled"));
        channel = fixture.CreateChannel(accepted, protocol);
        fixture.transport.Receive(CancellationSetup.EncodeOpen(protocol));
        accepted.Complete(
            hasAck
                ? HandshakeDecision<Session, Unit>.Accept(new Session("hello"))
                : HandshakeDecision<Unit, Unit>.Accept(default)
        );
        Assert.Equal(
            [DecisionSetup.DescribeAck(0, hasAck ? "0568656c6c6f" : "")],
            fixture.TakeFrames()
        );
        channel.Close();
        fixture.TakeFrames();

        var failure = new InvalidOperationException("application");
        channel = fixture.CreateChannel(new PendingRouter(() => throw failure), protocol);
        fixture.transport.Receive(CancellationSetup.EncodeOpen(protocol));

        Assert.Same(failure, Record.Exception(() => channel.Close()));
        Assert.Equal(Enumerable.Repeat("close:ClosedChannel", 3), fixture.names);
        Assert.False(fixture.IsAttached(protocol));
        Assert.Empty(fixture.TakeFrames());
    }
}
