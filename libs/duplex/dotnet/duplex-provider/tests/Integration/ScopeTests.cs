using Typeport.Duplex.Integration;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests.Integration;

public sealed class ScopeTests : ScopeSetup
{
    [Fact]
    public void should_revoke_preparation_start_and_input_scopes_on_return()
    {
        var events = new EndpointEvents();
        var channel = Register(events);
        Assert.Throws<InvalidOperationException>(() => events.Preparation!.GetRandomBytes());
        Assert.Equal(ControlResult.Stale, events.Startup!.TryListen());
        transport.Receive(open);
        var input = events.Input!;
        Assert.False(input.IsCurrent());
        Assert.False(input.TryInstall());
        Assert.False(input.TryClose(ErrorCode.Denial));
        Assert.Throws<InvalidOperationException>(() => input.Claim(() => { }));
        Assert.Equal(ControlResult.Stale, input.TryRefuse(refusal));
        Assert.Null(channel.CloseReason);
        Assert.Null(channel.Connection);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_require_owner_thread_and_an_unconsumed_completion()
    {
        var events = new EndpointEvents();
        DecisionAttempt? attempt = null;
        events.OnInput = input => attempt = input.Claim(() => { });
        var channel = Register(events);
        transport.Receive(open);
        var decisions = 0;
        Exception? error = null;
        var accepted = false;
        var duplicate = false;
        var worker = new Thread(() =>
        {
            error = Record.Exception(() => attempt!.DecodeOpen());
            accepted = attempt!.TryPost(() =>
            {
                decisions++;
                var reply = PrepareAck(attempt);
                attempt.Submit(turn => turn.TryCommit(turn.AssignConnection(reply, 9)));
            });
            duplicate = attempt.TryPost(() => decisions++);
        });
        worker.Start();
        worker.Join();
        Assert.IsType<InvalidOperationException>(error);
        Assert.True(accepted);
        Assert.False(duplicate);
        Assert.Equal(0, decisions);
        hub.RunReadyWork();
        Assert.Equal(1, decisions);
        Assert.Equal(9u, channel.Connection);
        Assert.True(attempt!.IsRevoked);
        Assert.Throws<InvalidOperationException>(() => PrepareAck(attempt));
        attempt.Submit(_ => throw new InvalidOperationException());
        Assert.Equal(["Ack"], driver.ReadFrames());
    }

    [Fact]
    public void should_revoke_a_writer_turn_before_a_capacity_retry()
    {
        ControlTransition? blocked = null;
        var events = new EndpointEvents();
        var channel = Register(events);
        events.OnInput = input =>
        {
            var attempt = input.Claim(() => { });
            var reply = PrepareAck(attempt);
            attempt.Submit(turn =>
            {
                if (blocked == null)
                {
                    reply = turn.AssignConnection(reply, 42);
                    blocked = turn;
                }
                else
                {
                    Assert.NotSame(blocked, turn);
                    Assert.Equal(ControlResult.Stale, blocked.TryCommit(reply));
                }
                return turn.TryCommit(reply);
            });
        };
        driver.QueuedBytes = 16 << 20;
        transport.Receive(open);
        Assert.False(blocked!.IsCurrent());
        Assert.Throws<InvalidOperationException>(() => blocked.GetRandomBytes());
        Assert.Null(channel.Connection);
        driver.QueuedBytes = 0;
        now += 10;
        hub.RunReadyWork();
        Assert.Equal(42u, channel.Connection);
        Assert.Equal(["Ack"], driver.ReadFrames());
    }

    [Fact]
    public void should_reject_a_prior_ack_even_after_both_numeric_ids_repeat()
    {
        HandshakeMessage? previous = null;
        var events = new EndpointEvents();
        var channel = Register(events);
        events.OnInput = input =>
        {
            var attempt = input.Claim(() => { });
            var ack = PrepareAck(attempt);
            attempt.Submit(turn =>
            {
                if (previous != null)
                    Assert.Equal(ControlResult.Stale, turn.TryCommit(previous));
                var message = turn.AssignConnection(ack, 1);
                previous ??= message;
                return turn.TryCommit(message);
            });
        };
        transport.Receive(open);
        transport.Receive(EncodeClose());
        transport.Receive(open);
        Assert.Equal(1u, channel.Connection);
        events.OnInput = input => Assert.Equal(ControlResult.Stale, input.TryReplay(previous!));
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(["Ack", "Ack"], driver.ReadFrames());
    }

    [Fact]
    public void should_release_a_claim_after_the_policy_throws_and_preserve_both_failures()
    {
        var application = new InvalidOperationException();
        var cancellation = new ArgumentException();
        var events = new EndpointEvents();
        var channel = Register(events);
        events.OnInput = input =>
        {
            input.Claim(() => throw cancellation);
            throw application;
        };
        var failures = Assert.Throws<AggregateException>(() => transport.Receive(open));
        Assert.Equal([application, cancellation], failures.InnerExceptions);
        events.OnInput = input =>
        {
            var attempt = input.Claim(() => { });
            var ack = PrepareAck(attempt);
            attempt.Submit(turn => turn.TryCommit(turn.AssignConnection(ack, 2)));
        };
        transport.Receive(open);
        Assert.Equal(2u, channel.Connection);
    }
}
