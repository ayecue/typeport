using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Diagnostics.Events.Tests.Support.LogSetup;

namespace Typeport.Duplex.Diagnostics.Events.Tests;

public class EventLogTests
{
    [Fact]
    public void should_count_sessions_whose_activation_the_log_excludes()
    {
        var (sink, reader) = Create(LogSeverity.Warning);
        var route = sink.CreateRoute(7, Role.Provider);
        route.RecordActivation(ProtocolVersion, ProtocolVersion);
        route.RecordSessionEnd(ErrorCode.Timeout);
        route.RecordActivation(ProtocolVersion, ProtocolVersion);

        route.RecordDegradation();

        var entry = Assert.Single(Read(reader));
        Assert.Equal(LogEventKind.HealthDegraded, entry.Kind);
        Assert.Equal(2, entry.Session);
        Assert.Equal(7u, entry.Channel);
        Assert.Equal(1, entry.Sequence);
        Assert.Equal(0, reader.LostEvents);
    }

    [Fact]
    public void should_count_the_sessions_of_each_channel_separately()
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var first = sink.CreateRoute(1, Role.Provider);
        var second = sink.CreateRoute(2, Role.Client);

        first.RecordActivation(ProtocolVersion, ProtocolVersion);
        first.RecordActivation(ProtocolVersion, ProtocolVersion);
        second.RecordActivation(ProtocolVersion, ProtocolVersion);

        Assert.Equal(
            [(1u, 1L), (1u, 2L), (2u, 1L)],
            Read(reader).Select(entry => (entry.Channel!.Value, entry.Session!.Value))
        );
    }

    [Fact]
    public void should_replace_the_oldest_events_and_report_the_number()
    {
        var (sink, reader) = Create(LogSeverity.Information, capacity: 2);
        var route = sink.CreateRoute(1, Role.Provider);
        for (var session = 0; session < 5; session++)
            route.RecordActivation(ProtocolVersion, ProtocolVersion);

        Assert.Equal(3, reader.LostEvents);
        Assert.Equal([4, 5], Read(reader).Select(entry => entry.Sequence));
    }

    [Fact]
    public void should_record_nothing_after_the_end()
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var route = sink.CreateRoute(1, Role.Provider);
        sink.BeginEnd(ErrorCode.ConnectionLoss, FailureCategory.Read);
        route.RecordClose(ErrorCode.ConnectionLoss, OpeningState.Listening, isLocal: false);
        sink.FinishEnd();

        route.RecordActivation(ProtocolVersion, ProtocolVersion);

        Assert.Equal(
            [LogEventKind.ChannelClosed, LogEventKind.TransportEnded],
            Read(reader).Select(entry => entry.Kind)
        );
        Assert.Equal(FailureCategory.Read, reader.Failure);
    }

    [Fact]
    public void should_keep_the_events_of_transports_with_the_same_options_separate()
    {
        var options = new TransportOptions(
            events: new EventLogCollector(new LogOptions(LogSeverity.Information))
        );
        var hub = new Hub(() => 0);
        var first = new QueuingDriver().CreateTransport(hub, options);
        var second = new QueuingDriver().CreateTransport(hub, options);
        Assert.True(first.TryTakeLogReader(out var log));
        Assert.True(second.TryTakeLogReader(out var other));

        first.Disconnect();

        Assert.Equal(1, log.UnreadCount);
        Assert.Equal(0, other.UnreadCount);
        Assert.False(first.TryTakeLogReader(out _));
    }
}
