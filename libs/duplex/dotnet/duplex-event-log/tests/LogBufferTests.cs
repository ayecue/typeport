using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Diagnostics.Events.Tests.Support.LogSetup;

namespace Typeport.Duplex.Diagnostics.Events.Tests;

public sealed class LogBufferTests
{
    [Fact]
    public void should_wrap_ring_slots_without_overwriting_unread_events()
    {
        var (sink, reader) = Create(LogSeverity.Information, capacity: 3);
        var route = sink.CreateRoute(1u, Role.Provider);

        for (var index = 0; index < 3; index++)
            route.RecordActivation(ProtocolVersion, ProtocolVersion);

        var first = new LogEvent[2];
        Assert.Equal(2, reader.Read(first));
        Assert.Equal(new long[] { 1, 2 }, first.Select(item => item.Sequence));
        Assert.Equal(1, reader.UnreadCount);

        for (var index = 0; index < 2; index++)
            route.RecordActivation(ProtocolVersion, ProtocolVersion);

        Assert.Equal(3, reader.UnreadCount);
        Assert.Equal(0, reader.LostEvents);

        var remainder = new LogEvent[5];
        Assert.Equal(3, reader.Read(remainder));
        Assert.Equal(new long[] { 3, 4, 5 }, remainder.Take(3).Select(item => item.Sequence));
        Assert.Equal(new long[] { 3, 4, 5 }, remainder.Take(3).Select(item => item.Session ?? -1L));
        Assert.Equal(0, reader.UnreadCount);
    }

    [Fact]
    public void should_saturate_capacity_one_to_latest_event()
    {
        var (sink, reader) = Create(LogSeverity.Warning, capacity: 1);
        var route = sink.CreateRoute(3u, Role.Client);

        for (var index = 0; index < 4; index++)
            route.RecordDegradation();

        Assert.Equal(1, reader.UnreadCount);
        Assert.Equal(3, reader.LostEvents);
        var entry = Assert.Single(Read(reader));
        Assert.Equal(4L, entry.Sequence);
        Assert.Equal(LogEventKind.HealthDegradation, entry.Kind);
        Assert.Equal(0, reader.UnreadCount);
    }

    [Fact]
    public void should_write_only_the_returned_count_into_target_span()
    {
        var (sink, reader) = Create(LogSeverity.Warning, capacity: 4);
        var route = sink.CreateRoute(1u, Role.Provider);

        route.RecordDegradation();
        var seed = new LogEvent[1];
        Assert.Equal(1, reader.Read(seed));

        route.RecordDegradation();
        route.RecordDegradation();
        Assert.Equal(0, reader.Read(Span<LogEvent>.Empty));
        Assert.Equal(2, reader.UnreadCount);

        var target = new[] { seed[0], seed[0], seed[0] };
        Assert.Equal(2, reader.Read(target));

        Assert.Equal(2L, target[0].Sequence);
        Assert.Equal(3L, target[1].Sequence);
        Assert.Equal(1L, target[2].Sequence);
        Assert.Equal(0, reader.UnreadCount);
    }

    [Fact]
    public void should_not_add_sequence_gaps_for_severity_filtered_events()
    {
        var (sink, reader) = Create(LogSeverity.Warning, capacity: 4);
        var route = sink.CreateRoute(1u, Role.Provider);

        for (var index = 0; index < 10; index++)
        {
            route.RecordActivation(ProtocolVersion, ProtocolVersion);
            route.RecordSessionEnd(ErrorCode.Timeout);
        }

        Assert.Equal(0, reader.UnreadCount);
        Assert.Equal(0, reader.LostEvents);

        route.RecordDegradation();
        route.RecordDegradation();

        Assert.Equal(new long[] { 1, 2 }, Read(reader).Select(item => item.Sequence));
        Assert.Equal(0, reader.LostEvents);
    }

    [Fact]
    public void should_report_no_reader_for_transport_without_event_log_collector()
    {
        var transport = new QueuingDriver().CreateTransport(new Hub(() => 0));

        var result = transport.TryTakeLogReader(out var reader);

        Assert.False(result);
        Assert.Null(reader);
        transport.Disconnect();
    }

    [Fact]
    public void should_clear_out_reader_when_log_reader_already_taken()
    {
        var options = new TransportOptions(events: new EventLogCollector(new LogOptions()));
        var transport = new QueuingDriver().CreateTransport(new Hub(() => 0), options: options);

        Assert.True(transport.TryTakeLogReader(out var first));
        Assert.NotNull(first);
        Assert.False(transport.TryTakeLogReader(out var second));
        Assert.Null(second);
        transport.Disconnect();
    }
}
