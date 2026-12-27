using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;
using static Typeport.Duplex.Tests.MetricSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class DecisionTests
{
    [Fact]
    public void should_separate_the_decision_from_its_unsent_reply()
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        var decision = new TaskCompletionSource<HandshakeDecision<Session, Denial>>();
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(decision.Task) }
        );
        Assert.Equal(HandshakeState.Idle, ReadState(service));

        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.Equal(HandshakeState.Validating, ReadState(service));
        fixture.driver.QueuedBytes = FullQueue;
        decision.SetResult(DecisionSetup.acceptance);
        fixture.hub.RunReadyWork();
        Assert.Equal(HandshakeState.Processing, ReadState(service));
        fixture.driver.QueuedBytes = 0;
        fixture.now += FallbackMilliseconds;
        fixture.hub.RunReadyWork();

        Assert.Equal(HandshakeState.Success, ReadState(service));
    }

    [Fact]
    public void should_not_report_a_reply_in_preparation_as_waiting_for_output()
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) }
        );
        var states = new List<HandshakeState>();
        fixture.driver.OnCapacity = () => states.Add(ReadState(service));
        fixture.driver.OnRandom = () =>
        {
            states.Add(ReadState(service));
            fixture.driver.OnCapacity = () => states.Add(ReadState(service));
        };

        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Equal(Enumerable.Repeat(HandshakeState.Validating, 3), states);
        Assert.Equal(HandshakeState.Success, ReadState(service));
    }

    [Fact]
    public void should_report_a_reply_that_resumes_as_waiting_for_output()
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) }
        );
        fixture.driver.QueuedBytes = FullQueue;
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.driver.QueuedBytes = 0;
        fixture.driver.OnRandom = () => service.Close();

        fixture.now += FallbackMilliseconds;
        fixture.hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(fixture.transport));
        Assert.Equal(LogEventKind.ChannelClosure, entry.Kind);
        Assert.Equal(HandshakeState.Processing, entry.HandshakeState);
    }

    [Theory]
    [InlineData(0, HandshakeState.Validating)]
    [InlineData(FullQueue, HandshakeState.Processing)]
    public void should_report_whether_a_refusal_waited_for_output(
        long queuedBytes,
        HandshakeState expected
    )
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        fixture.CreateService(
            new DecisionRouter
            {
                OnHandshake = (_, _) =>
                    new(HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken)),
            }
        );
        fixture.driver.QueuedBytes = queuedBytes;
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.driver.QueuedBytes = 0;
        fixture.now += FallbackMilliseconds;
        fixture.hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(fixture.transport));
        Assert.Equal(LogEventKind.HandshakeRefusal, entry.Kind);
        Assert.Equal(expected, entry.HandshakeState);
    }

    [Fact]
    public void should_report_an_accepted_client_without_a_reply_as_a_failed_handshake()
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) }
        );
        fixture.driver.OnRandom = () => throw new InvalidOperationException("secret");

        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        Assert.Empty(fixture.TakeFrames());
        var entry = Assert.Single(MonitorSetup.TakeEvents(fixture.transport));
        Assert.Equal(LogEventKind.HandshakeFailure, entry.Kind);
        Assert.Equal(Role.Provider, entry.Role);
        Assert.Null(entry.Reason);
    }

    [Theory]
    [InlineData(ErrorCode.Denial)]
    [InlineData(ErrorCode.HandlerFailure)]
    [InlineData(ErrorCode.MalformedMessage)]
    public void should_report_each_refused_client_once(ErrorCode reason)
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        var service = fixture.CreateService(
            new DecisionRouter
            {
                OnHandshake = (_, _) =>
                    reason == ErrorCode.Denial
                        ? new(HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken))
                        : throw new ApplicationException("secret"),
            }
        );

        fixture.transport.Receive(
            DecisionSetup.EncodeOpen(0, reason == ErrorCode.MalformedMessage ? "05" : null)
        );
        fixture.hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(fixture.transport));
        Assert.Equal(LogEventKind.HandshakeRefusal, entry.Kind);
        Assert.Equal(LogSeverity.Warning, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(Role.Provider, entry.Role);
        Assert.Null(entry.Session);
        Assert.Equal(0, MonitorSetup.ReadDetailed(service).Counters.SessionsStarted);
        Assert.Equal(HandshakeState.Idle, ReadState(service));
    }

    [Fact]
    public void should_not_report_busy_replies_replays_or_incompatible_probes()
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) }
        );
        fixture.transport.Receive(
            DecisionSetup.EncodeControl(new Control(FrameKind.Open) { Id = 9 })
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));

        fixture.transport.Receive(DecisionSetup.EncodeOpen(3));
        fixture.transport.Receive(DecisionSetup.EncodeOpen(4));
        fixture.hub.RunReadyWork();

        Assert.Equal(
            LogEventKind.SessionActivation,
            Assert.Single(MonitorSetup.TakeEvents(fixture.transport)).Kind
        );
        Assert.Equal(1, MonitorSetup.ReadDetailed(service).Counters.SessionsStarted);
    }

    [Fact]
    public void should_not_report_a_refusal_for_a_decision_the_close_cancels()
    {
        var fixture = new DecisionSetup(MonitorSetup.Options);
        var decision = new TaskCompletionSource<HandshakeDecision<Session, Denial>>();
        var service = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(decision.Task) }
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen());

        service.Close();
        decision.SetResult(HandshakeDecision<Session, Denial>.Refuse(Denial.WrongToken));
        fixture.hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(fixture.transport));
        Assert.Equal(LogEventKind.ChannelClosure, entry.Kind);
        Assert.Equal(HandshakeState.Validating, entry.HandshakeState);
    }
}
