using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class ClientMonitorSetup() : ClientSetup(MonitorSetup.Options)
{
    private protected static OpeningState ReadState(DuplexChannel channel) =>
        MonitorSetup.ReadDetailed(channel).Gauges!.Value.OpeningState;

    private protected void AssertFailure(
        DuplexChannel channel,
        ErrorCode reason,
        OpeningState state
    )
    {
        var final = MonitorSetup.ReadDetailed(channel);
        Assert.Equal(ChannelPhase.Ended, final.Phase);
        Assert.Equal(reason, final.CloseReason);
        Assert.Equal(state, final.Gauges!.Value.OpeningState);
        Assert.Equal(0, final.Counters.SessionsStarted);
        Assert.Equal(0, final.Counters.SessionsEnded);
        Assert.Equal(0, final.Counters.OverloadCloses);
        var entry = Assert.Single(
            MonitorSetup.TakeEvents(transport),
            entry => entry.Kind != LogEventKind.TransportEnded
        );
        Assert.Equal(LogEventKind.OpeningFailed, entry.Kind);
        Assert.Equal(LogSeverity.Warning, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(state, entry.OpeningState);
        Assert.Equal(Role.Client, entry.Role);
        Assert.Null(entry.Session);
    }
}
