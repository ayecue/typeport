using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Monitoring;

public class PeerTests() : PeerSetup(MonitorSetup.Options)
{
    [Fact]
    public void should_report_a_denial_once_on_each_side()
    {
        var service = CreateService();
        // An existing client would respond to the first Listen with another Open.
        hub.RunReadyWork();
        var member = CreateMember("wrong");

        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Denial, member.CloseReason);
        var refusal = Assert.Single(MonitorSetup.TakeEvents(providerTransport));
        Assert.Equal(LogEventKind.HandshakeRefusal, refusal.Kind);
        Assert.Equal(Role.Provider, refusal.Role);
        Assert.Equal(ErrorCode.Denial, refusal.Reason);
        var failure = Assert.Single(MonitorSetup.TakeEvents(clientTransport));
        Assert.Equal(LogEventKind.HandshakeFailure, failure.Kind);
        Assert.Equal(Role.Client, failure.Role);
        Assert.Equal(ErrorCode.Denial, failure.Reason);
        Assert.Equal(
            HandshakeState.Idle,
            MonitorSetup.ReadDetailed(service).Gauges!.Value.HandshakeState
        );
    }

    [Fact]
    public void should_report_one_session_on_each_side()
    {
        var service = CreateService();
        var member = CreateMember("t0k");

        hub.RunReadyWork();

        foreach (var channel in new DuplexChannel[] { service, member })
        {
            var metrics = MonitorSetup.ReadDetailed(channel);
            Assert.Equal(HandshakeState.Success, metrics.Gauges!.Value.HandshakeState);
            Assert.Equal(1, metrics.Counters.SessionsStarted);
        }
        foreach (var transport in new[] { clientTransport, providerTransport })
            Assert.Equal(
                LogEventKind.SessionActivation,
                Assert.Single(MonitorSetup.TakeEvents(transport)).Kind
            );
    }
}
