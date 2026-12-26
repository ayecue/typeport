using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;
using static Typeport.Duplex.Tests.MetricSetup;

namespace Typeport.Duplex.Tests.Monitoring;

public class DecisionTests() : DecisionSetup(MonitorSetup.Options)
{
    [Fact]
    public void should_separate_the_decision_from_its_unsent_reply()
    {
        var decision = new TaskCompletionSource<OpenDecision<Session, Denial>>();
        var service = CreateService(new DecisionRouter { OnOpen = (_, _) => new(decision.Task) });
        Assert.Equal(OpeningState.Listening, ReadState(service));

        transport.Receive(EncodeOpen());
        Assert.Equal(OpeningState.WaitingForDecision, ReadState(service));
        driver.QueuedBytes = FullQueue;
        decision.SetResult(acceptance);
        hub.RunReadyWork();
        Assert.Equal(OpeningState.WaitingForOutput, ReadState(service));
        driver.QueuedBytes = 0;
        now += FallbackMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(OpeningState.Active, ReadState(service));
    }

    [Fact]
    public void should_not_report_a_reply_in_preparation_as_waiting_for_output()
    {
        var service = CreateService(new DecisionRouter { OnOpen = (_, _) => new(acceptance) });
        var states = new List<OpeningState>();
        driver.OnCapacity = () => states.Add(ReadState(service));
        driver.OnRandom = () =>
        {
            states.Add(ReadState(service));
            driver.OnCapacity = () => states.Add(ReadState(service));
        };

        transport.Receive(EncodeOpen());

        Assert.Equal(Enumerable.Repeat(OpeningState.WaitingForDecision, 3), states);
        Assert.Equal(OpeningState.Active, ReadState(service));
    }

    [Fact]
    public void should_report_a_reply_that_resumes_as_waiting_for_output()
    {
        var service = CreateService(new DecisionRouter { OnOpen = (_, _) => new(acceptance) });
        driver.QueuedBytes = FullQueue;
        transport.Receive(EncodeOpen());
        driver.QueuedBytes = 0;
        driver.OnRandom = () => service.Close();

        now += FallbackMilliseconds;
        hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(transport));
        Assert.Equal(LogEventKind.ChannelClosed, entry.Kind);
        Assert.Equal(OpeningState.WaitingForOutput, entry.OpeningState);
    }

    [Theory]
    [InlineData(0, OpeningState.WaitingForDecision)]
    [InlineData(FullQueue, OpeningState.WaitingForOutput)]
    public void should_report_whether_a_refusal_waited_for_output(
        long queuedBytes,
        OpeningState expected
    )
    {
        CreateService(
            new DecisionRouter
            {
                OnOpen = (_, _) => new(OpenDecision<Session, Denial>.Refuse(Denial.WrongToken)),
            }
        );
        driver.QueuedBytes = queuedBytes;
        transport.Receive(EncodeOpen());
        driver.QueuedBytes = 0;
        now += FallbackMilliseconds;
        hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(transport));
        Assert.Equal(LogEventKind.HandshakeRefused, entry.Kind);
        Assert.Equal(expected, entry.OpeningState);
    }

    [Fact]
    public void should_report_an_accepted_client_without_a_reply_as_a_failed_opening()
    {
        CreateService(new DecisionRouter { OnOpen = (_, _) => new(acceptance) });
        driver.OnRandom = () => throw new InvalidOperationException("secret");

        transport.Receive(EncodeOpen());

        Assert.Empty(TakeFrames());
        var entry = Assert.Single(MonitorSetup.TakeEvents(transport));
        Assert.Equal(LogEventKind.OpeningFailed, entry.Kind);
        Assert.Equal(Role.Provider, entry.Role);
        Assert.Null(entry.Reason);
    }

    [Theory]
    [InlineData(ErrorCode.Denial)]
    [InlineData(ErrorCode.HandlerFailure)]
    [InlineData(ErrorCode.MalformedMessage)]
    public void should_report_each_refused_client_once(ErrorCode reason)
    {
        var service = CreateService(
            new DecisionRouter
            {
                OnOpen = (_, _) =>
                    reason == ErrorCode.Denial
                        ? new(OpenDecision<Session, Denial>.Refuse(Denial.WrongToken))
                        : throw new ApplicationException("secret"),
            }
        );

        transport.Receive(EncodeOpen(0, reason == ErrorCode.MalformedMessage ? "05" : null));
        hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(transport));
        Assert.Equal(LogEventKind.HandshakeRefused, entry.Kind);
        Assert.Equal(LogSeverity.Warning, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(Role.Provider, entry.Role);
        Assert.Null(entry.Session);
        Assert.Equal(0, MonitorSetup.ReadDetailed(service).Counters.SessionsStarted);
        Assert.Equal(OpeningState.Listening, ReadState(service));
    }

    [Fact]
    public void should_not_report_busy_replies_replays_or_incompatible_probes()
    {
        var service = CreateService(new DecisionRouter { OnOpen = (_, _) => new(acceptance) });
        transport.Receive(EncodeControl(new Control(FrameKind.Open) { Id = 9 }));
        transport.Receive(EncodeOpen(3));

        transport.Receive(EncodeOpen(3));
        transport.Receive(EncodeOpen(4));
        hub.RunReadyWork();

        Assert.Equal(
            LogEventKind.SessionActivated,
            Assert.Single(MonitorSetup.TakeEvents(transport)).Kind
        );
        Assert.Equal(1, MonitorSetup.ReadDetailed(service).Counters.SessionsStarted);
    }

    [Fact]
    public void should_not_report_a_refusal_for_a_decision_the_close_cancels()
    {
        var decision = new TaskCompletionSource<OpenDecision<Session, Denial>>();
        var service = CreateService(new DecisionRouter { OnOpen = (_, _) => new(decision.Task) });
        transport.Receive(EncodeOpen());

        service.Close();
        decision.SetResult(OpenDecision<Session, Denial>.Refuse(Denial.WrongToken));
        hub.RunReadyWork();

        var entry = Assert.Single(MonitorSetup.TakeEvents(transport));
        Assert.Equal(LogEventKind.ChannelClosed, entry.Kind);
        Assert.Equal(OpeningState.WaitingForDecision, entry.OpeningState);
    }
}
