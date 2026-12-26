using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Login.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DecisionCancellationTests : CancellationSetup
{
    [Theory]
    [InlineData("Close")]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_finish_the_end_before_surfacing_a_cancellation_error(string path)
    {
        var failure = new InvalidOperationException("application");
        var router = new PendingRouter(() => throw failure);
        var channel = CreateChannel(router);
        transport.OnShutdown += () => names.Add("shutdown");
        transport.Receive(EncodeOpen());

        Assert.Same(failure, Record.Exception(() => End(channel, path)));

        var reason = path == "Disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.True(router.Cancellation.IsCancellationRequested);
        Assert.Equal(reason, channel.CloseReason);
        Assert.False(IsAttached(Login.Definition));
        router.Complete(acceptance);
        Assert.Empty(TakeFrames());
        Assert.Equal([$"close:{reason}", "shutdown"], names);
        Assert.Null(channel.Connection);
        Assert.Equal(0, driver.IdentityCount);
        End(channel, path);
        Assert.False(hub.RunReadyWork());
        Assert.Equal(2, names.Count);
    }

    [Theory]
    [InlineData("CloseAll", true)]
    [InlineData("CloseAll", false)]
    [InlineData("Disconnect", true)]
    [InlineData("Disconnect", false)]
    public void should_end_an_active_sibling_despite_a_cancellation_error(string path, bool first)
    {
        var failure = new TimeoutException("application");
        var router = new PendingRouter(() => throw failure);
        var channel = first ? CreateChannel(router) : null;
        var sibling = ProviderSetup.CreateChannel(transport, []);
        sibling.OnEnd += reason => names.Add($"end:{reason}");
        sibling.OnClose += reason => names.Add($"sibling:{reason}");
        channel ??= CreateChannel(router);
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(EncodeOpen());
        TakeFrames();

        Assert.Same(failure, Record.Exception(() => End(channel, path)));

        var disconnects = path == "Disconnect";
        var reason = disconnects ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.Equal(reason, sibling.CloseReason);
        Assert.Null(sibling.Connection);
        Assert.False(IsAttached(Login.Definition));
        Assert.False(IsAttached(Calculation.Definition));
        string[] ends = [$"end:{reason}", $"sibling:{reason}"];
        Assert.Equal(first ? [$"close:{reason}", .. ends] : [.. ends, $"close:{reason}"], names);
        Assert.True(transport.Writer.IsIdle());
        Assert.Equal(disconnects ? 0 : 1, driver.SentBatches.Count);
        Assert.Equal(disconnects ? [] : [$"Close({reason})"], TakeFrames());
    }

    [Theory]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_aggregate_the_cancellation_errors_of_siblings(string path)
    {
        Exception[] failures = [new ApplicationException("first"), new TimeoutException("second")];
        var other = CreateProtocol(offset: 1);
        var channel = CreateChannel(new PendingRouter(() => throw failures[0]));
        CreateChannel(new PendingRouter(() => throw failures[1]), other, "sibling");
        transport.Receive(EncodeOpen());
        transport.Receive(EncodeOpen(other));

        var error = Assert.Throws<AggregateException>(() => End(channel, path));

        Assert.Equal(failures, error.InnerExceptions);
        var reason = path == "Disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.Equal([$"close:{reason}", $"sibling:{reason}"], names);
        Assert.False(IsAttached(Login.Definition));
        Assert.False(IsAttached(other));
    }

    [Fact]
    public void should_run_every_cancellation_callback_and_aggregate_their_errors()
    {
        Exception[] failures = [new ApplicationException("first"), new TimeoutException("second")];
        var channel = CreateChannel(
            new PendingRouter(
                () => throw failures[1],
                () => names.Add("canceled"),
                () => throw failures[0]
            )
        );
        transport.Receive(EncodeOpen());

        var error = Assert.Throws<AggregateException>(() => channel.Close());

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(["canceled", "close:ClosedChannel"], names);
    }

    [Theory]
    [InlineData("Close")]
    [InlineData("CloseAll")]
    [InlineData("Disconnect")]
    public void should_retain_the_cancellation_error_if_a_close_handler_fails(string path)
    {
        Exception[] failures = [new ApplicationException("cancel"), new TimeoutException("close")];
        var channel = CreateChannel(new PendingRouter(() => throw failures[0]));
        channel.OnClose += _ => throw failures[1];
        transport.Receive(EncodeOpen());

        var error = Assert.Throws<AggregateException>(() => End(channel, path));

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Single(names);
        Assert.False(IsAttached(Login.Definition));
    }

    [Fact]
    public void should_retain_the_cancellation_error_if_a_shutdown_handler_fails()
    {
        Exception[] failures =
        [
            new ApplicationException("cancel"),
            new TimeoutException("shutdown"),
        ];
        CreateChannel(new PendingRouter(() => throw failures[0]));
        transport.OnShutdown += () => throw failures[1];
        transport.Receive(EncodeOpen());

        var error = Assert.Throws<AggregateException>(transport.Disconnect);

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(["close:ConnectionLoss"], names);
    }

    [Fact]
    public void should_retain_the_cancellation_error_if_a_strategy_fails_to_release()
    {
        Exception[] failures =
        [
            new ApplicationException("release"),
            new TimeoutException("cancel"),
        ];
        var tracker = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        CreateChannel(new PendingRouter(() => throw failures[1]));
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        transport.Receive(EncodeOpen());
        TakeFrames();
        var strategy = transport.RegisterStrategy(new CallbackStrategy());
        tracker.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        strategy.OnRelease = () => throw failures[0];

        var error = Assert.Throws<AggregateException>(transport.Disconnect);

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(["close:ConnectionLoss"], names);
    }

    [Fact]
    public void should_retain_the_cancellation_error_of_a_sibling_if_the_final_flush_disconnects()
    {
        Exception[] failures = [new ApplicationException("cancel"), new TimeoutException("close")];
        CreateChannel(new PendingRouter(() => throw failures[0]));
        var sibling = ProviderSetup.CreateChannel(transport, []);
        sibling.OnClose += _ => throw failures[1];
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(EncodeOpen());
        TakeFrames();
        driver.OnSend = () => throw new IOException();

        var error = Assert.Throws<AggregateException>(() => sibling.Close());

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Equal(ErrorCode.ConnectionLoss, transport.EndReason);
        Assert.Equal(["close:ConnectionLoss"], names);
        Assert.False(IsAttached(Login.Definition));
        Assert.False(IsAttached(Calculation.Definition));
    }

    [Fact]
    public void should_propagate_a_cancellation_error_during_driver_submission()
    {
        var failure = new InvalidOperationException("application");
        var channel = CreateChannel(new PendingRouter(() => throw failure));
        var sibling = ProviderSetup.CreateChannel(transport, []);
        hub.RunReadyWork();
        transport.Receive(EncodeOpen());
        driver.OnSend = () => channel.Close();

        Assert.Same(
            failure,
            Record.Exception(() =>
            {
                transport.Receive(FixtureSetup.CreateOpenBatch());
                hub.RunReadyWork();
            })
        );

        Assert.Null(transport.EndReason);
        Assert.Equal(1u, sibling.Connection);
        Assert.Equal(["close:ClosedChannel"], names);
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
        Exception failure = isUnexpected
            ? new ApplicationException("driver")
            : new TimeoutException("driver");
        var cancellation = new InvalidOperationException("application");
        var router = new PendingRouter(() => throw cancellation);
        var channel = CreateChannel(router);
        transport.Receive(EncodeOpen());
        driver.OnRandom = () => throw failure;
        if (waits)
            driver.QueuedBytes = 16 << 20;
        router.Complete(acceptance);
        if (waits)
        {
            Assert.Empty(TakeFrames());
            Assert.False(router.Cancellation.IsCancellationRequested);
            driver.QueuedBytes = 0;
            now += 10;
        }

        var error = Record.Exception(() => hub.RunReadyWork());

        if (isUnexpected)
            Assert.Equal(
                [failure, cancellation],
                Assert.IsType<AggregateException>(error).InnerExceptions
            );
        else
            Assert.Same(cancellation, error);
        Assert.True(router.Cancellation.IsCancellationRequested);
        Assert.Null(channel.CloseReason);
        Assert.Empty(TakeFrames());
        transport.Receive(EncodeOpen());
        Assert.Equal([DescribeAck()], TakeFrames());
        Assert.Equal(2, router.OpenCount);
    }

    [Fact]
    public void should_report_a_cancellation_error_with_the_failure_of_a_refusal()
    {
        Exception[] failures =
        [
            new ApplicationException("driver"),
            new TimeoutException("application"),
        ];
        var router = new PendingRouter(() => throw failures[1]);
        CreateChannel(router);
        transport.Receive(EncodeOpen());
        driver.OnCapacity = () => throw failures[0];
        router.Complete(OpenDecision<Session, Denial>.Refuse(Denial.WrongToken));

        var error = Assert.Throws<AggregateException>(() => hub.RunReadyWork());

        Assert.Equal(failures, error.InnerExceptions);
        Assert.Empty(TakeFrames());
    }

    [Fact]
    public void should_decide_an_open_a_cancellation_callback_delivers()
    {
        var router = new PendingRouter(() => transport.Receive(EncodeOpen(4)));
        var channel = CreateChannel(router);
        transport.Receive(EncodeOpen(3));
        var first = router.Cancellation;
        driver.OnRandom = () => throw new TimeoutException();
        router.Complete(acceptance);

        Assert.Equal([DescribeAck(4)], TakeFrames());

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
        PendingRouter router = null!;
        HandshakeChannel channel = null!;
        router = new PendingRouter(() =>
        {
            var token = router.Cancellation;
            Assert.True(token.WaitHandle.WaitOne(0));
            token.Register(() => names.Add("inline"));
            channel.Close();
            transport.CloseAll(ErrorCode.ClosedChannel);
            transport.Disconnect();
            names.Add("canceled");
        });
        channel = CreateChannel(router);
        transport.Receive(EncodeOpen());

        End(channel, path);

        var reason = path == "Disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.ClosedChannel;
        Assert.Equal(["inline", "canceled", $"close:{reason}"], names);
        Assert.Equal(ErrorCode.ConnectionLoss, transport.EndReason);
        Assert.Empty(TakeFrames());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_never_cancel_a_decision_once_its_reply_is_committed(bool accepts)
    {
        var router = new PendingRouter(() => names.Add("canceled"));
        var channel = CreateChannel(router);
        transport.Receive(EncodeOpen());
        router.Complete(
            accepts ? acceptance : OpenDecision<Session, Denial>.Refuse(Denial.WrongToken)
        );
        Assert.Single(TakeFrames());

        channel.Close();

        Assert.Equal(["close:ClosedChannel"], names);
        // Work that a handler started can still use the token.
        Assert.False(router.Cancellation.WaitHandle.WaitOne(0));
        using var linked = CancellationTokenSource.CreateLinkedTokenSource(router.Cancellation);
        Assert.False(linked.IsCancellationRequested);
    }

    [Fact]
    public void should_leave_the_token_of_an_ended_attempt_usable_for_a_late_handler()
    {
        var router = new PendingRouter();
        var channel = CreateChannel(router);
        transport.Receive(EncodeOpen());
        channel.Close();

        var thread = new Thread(() =>
        {
            if (router.Cancellation.WaitHandle.WaitOne(0))
                router.Cancellation.Register(() => names.Add("inline"));
            router.Complete(acceptance);
        });
        thread.Start();
        thread.Join();

        Assert.Empty(TakeFrames());
        Assert.Equal(["close:ClosedChannel", "inline"], names);
        Assert.Null(channel.Connection);
    }

    [Theory]
    [MemberData(nameof(CreatePayloadSubsets))]
    public void should_decide_and_cancel_with_any_subset_of_handshake_payloads(
        bool hasOpen,
        bool hasAck,
        bool hasRefusal
    )
    {
        var protocol = CreateProtocol(hasOpen, hasAck, hasRefusal);
        var refused = new PendingRouter(() => names.Add("canceled"));
        var channel = CreateChannel(refused, protocol);
        transport.Receive(EncodeOpen(protocol));
        Assert.IsType(hasOpen ? typeof(Credentials) : typeof(Unit), refused.Open);
        refused.Complete(
            hasRefusal
                ? OpenDecision<Unit, Denial>.Refuse(Denial.WrongToken)
                : OpenDecision<Unit, Unit>.Refuse(default)
        );
        Assert.Equal([DescribeRefusal(ErrorCode.Denial, hasRefusal ? "01" : "")], TakeFrames());
        channel.Close();

        var accepted = new PendingRouter(() => names.Add("canceled"));
        channel = CreateChannel(accepted, protocol);
        transport.Receive(EncodeOpen(protocol));
        accepted.Complete(
            hasAck
                ? OpenDecision<Session, Unit>.Accept(new Session("hello"))
                : OpenDecision<Unit, Unit>.Accept(default)
        );
        Assert.Equal([DescribeAck(0, hasAck ? "0568656c6c6f" : "")], TakeFrames());
        channel.Close();
        TakeFrames();

        var failure = new InvalidOperationException("application");
        channel = CreateChannel(new PendingRouter(() => throw failure), protocol);
        transport.Receive(EncodeOpen(protocol));

        Assert.Same(failure, Record.Exception(() => channel.Close()));
        Assert.Equal(Enumerable.Repeat("close:ClosedChannel", 3), names);
        Assert.False(IsAttached(protocol));
        Assert.Empty(TakeFrames());
    }
}
