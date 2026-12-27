using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class ClientMonitorSetup() : ClientSetup(MonitorSetup.Options)
{
    internal static HandshakeState ReadState(DuplexChannel channel) =>
        MonitorSetup.ReadDetailed(channel).Gauges!.Value.HandshakeState;

    internal void AssertFailure(DuplexChannel channel, ErrorCode reason, HandshakeState state)
    {
        var final = MonitorSetup.ReadDetailed(channel);
        Assert.Equal(ChannelPhase.End, final.Phase);
        Assert.Equal(reason, final.CloseReason);
        Assert.Equal(state, final.Gauges!.Value.HandshakeState);
        Assert.Equal(0, final.Counters.SessionsStarted);
        Assert.Equal(0, final.Counters.SessionsEnded);
        Assert.Equal(0, final.Counters.OverloadCloses);
        var entry = Assert.Single(
            MonitorSetup.TakeEvents(transport),
            entry => entry.Kind != LogEventKind.TransportEnd
        );
        Assert.Equal(LogEventKind.HandshakeFailure, entry.Kind);
        Assert.Equal(LogSeverity.Warning, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(state, entry.HandshakeState);
        Assert.Equal(Role.Client, entry.Role);
        Assert.Null(entry.Session);
    }
}
