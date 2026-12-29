using static Typeport.Duplex.Diagnostics.Events.Tests.Support.LogSetup;

namespace Typeport.Duplex.Diagnostics.Events.Tests;

public sealed class RouteEventTests
{
    [Fact]
    public void should_record_activation_versions_role_and_first_session()
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var route = sink.CreateRoute(9u, Role.Client);
        var core = new VersionNumber(1, 2);
        var protocol = new VersionNumber(3, 4);

        route.RecordActivation(core, protocol);

        var entry = Assert.Single(Read(reader));
        Assert.Equal(LogEventKind.SessionActivation, entry.Kind);
        Assert.Equal(LogSeverity.Information, entry.Severity);
        Assert.Equal(9u, entry.Channel);
        Assert.Equal(Role.Client, entry.Role);
        Assert.Equal(1L, entry.Session);
        Assert.Equal(core, entry.Core);
        Assert.Equal(protocol, entry.Protocol);
        Assert.Null(entry.Reason);
        Assert.Null(entry.Failure);
        Assert.Null(entry.HandshakeState);
    }

    [Theory]
    [InlineData(ErrorCode.Overload, HandshakeState.Success, true, LogSeverity.Warning, 1L)]
    [InlineData(ErrorCode.Overload, HandshakeState.Success, false, LogSeverity.Information, 1L)]
    [InlineData(ErrorCode.Timeout, HandshakeState.Success, true, LogSeverity.Information, 1L)]
    [InlineData(ErrorCode.Overload, HandshakeState.Idle, true, LogSeverity.Warning, null)]
    [InlineData(ErrorCode.Overload, HandshakeState.InFlight, false, LogSeverity.Information, null)]
    [InlineData(
        ErrorCode.ClosedChannel,
        HandshakeState.Validating,
        true,
        LogSeverity.Information,
        null
    )]
    [InlineData(
        ErrorCode.ClosedChannel,
        HandshakeState.Processing,
        false,
        LogSeverity.Information,
        null
    )]
    public void should_apply_close_severity_and_session_rules(
        ErrorCode reason,
        HandshakeState state,
        bool isLocal,
        LogSeverity severity,
        long? session
    )
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var route = sink.CreateRoute(4u, Role.Provider);
        route.RecordActivation(ProtocolVersion, ProtocolVersion);
        Read(reader);

        route.RecordClose(reason, state, isLocal);

        var entry = Assert.Single(Read(reader));
        Assert.Equal(LogEventKind.ChannelClosure, entry.Kind);
        Assert.Equal(severity, entry.Severity);
        Assert.Equal(reason, entry.Reason);
        Assert.Equal(state, entry.HandshakeState);
        Assert.Equal(session, entry.Session);
        Assert.Null(entry.Failure);
        Assert.Equal(4u, entry.Channel);
        Assert.Equal(Role.Provider, entry.Role);
    }

    [Fact]
    public void should_omit_session_for_handshake_failure_and_refusal_after_prior_session()
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var route = sink.CreateRoute(6u, Role.Client);
        route.RecordActivation(ProtocolVersion, ProtocolVersion);

        route.RecordHandshakeFailure(HandshakeState.InFlight, reason: null);
        route.RecordRefusal(HandshakeState.Validating, ErrorCode.Denial);

        var items = Read(reader);
        Assert.Equal(3, items.Length);

        Assert.Equal(LogEventKind.HandshakeFailure, items[1].Kind);
        Assert.Equal(LogSeverity.Warning, items[1].Severity);
        Assert.Null(items[1].Session);
        Assert.Null(items[1].Reason);
        Assert.Equal(HandshakeState.InFlight, items[1].HandshakeState);
        Assert.Equal(6u, items[1].Channel);
        Assert.Equal(Role.Client, items[1].Role);

        Assert.Equal(LogEventKind.HandshakeRefusal, items[2].Kind);
        Assert.Equal(LogSeverity.Warning, items[2].Severity);
        Assert.Null(items[2].Session);
        Assert.Equal(ErrorCode.Denial, items[2].Reason);
        Assert.Equal(HandshakeState.Validating, items[2].HandshakeState);
        Assert.Equal(new long[] { 2, 3 }, new[] { items[1].Sequence, items[2].Sequence });
    }

    [Fact]
    public void should_track_session_counter_across_end_health_and_recovery_events()
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var route = sink.CreateRoute(2u, Role.Provider);
        route.RecordActivation(ProtocolVersion, ProtocolVersion);
        route.RecordActivation(ProtocolVersion, ProtocolVersion);
        route.RecordSessionEnd(ErrorCode.Timeout);
        route.RecordDegradation();
        route.RecordRecovery();

        var items = Read(reader);

        Assert.Equal(5, items.Length);
        Assert.Equal(1L, items[0].Session);
        Assert.Equal(2L, items[1].Session);
        Assert.All(items.Skip(2), item => Assert.Equal(2L, item.Session));
        Assert.Equal(LogEventKind.SessionEnd, items[2].Kind);
        Assert.Equal(ErrorCode.Timeout, items[2].Reason);
        Assert.Equal(LogSeverity.Information, items[2].Severity);
        Assert.Equal(LogEventKind.HealthDegradation, items[3].Kind);
        Assert.Equal(LogSeverity.Warning, items[3].Severity);
        Assert.Null(items[3].Reason);
        Assert.Equal(LogEventKind.HealthRecovery, items[4].Kind);
        Assert.Equal(LogSeverity.Information, items[4].Severity);
        Assert.Null(items[4].Reason);
    }
}
