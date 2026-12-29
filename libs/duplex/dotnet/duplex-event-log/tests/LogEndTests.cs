using static Typeport.Duplex.Diagnostics.Events.Tests.Support.LogSetup;

namespace Typeport.Duplex.Diagnostics.Events.Tests;

public sealed class LogEndTests
{
    [Fact]
    public void should_expose_null_end_reason_and_failure_before_end()
    {
        var (_, reader) = Create(LogSeverity.Information);

        Assert.Null(reader.EndReason);
        Assert.Null(reader.Failure);
        Assert.Equal(0, reader.UnreadCount);
        Assert.Equal(0, reader.LostEvents);
    }

    [Fact]
    public void should_record_information_end_event_when_minimum_is_information()
    {
        var (sink, reader) = Create(LogSeverity.Information);
        var route = sink.CreateRoute(1u, Role.Provider);

        sink.BeginEnd(ErrorCode.ClosedChannel, failure: null);
        Assert.Equal(ErrorCode.ClosedChannel, reader.EndReason);
        Assert.Null(reader.Failure);
        sink.FinishEnd();

        var entry = Assert.Single(Read(reader));
        Assert.Equal(LogEventKind.TransportEnd, entry.Kind);
        Assert.Equal(LogSeverity.Information, entry.Severity);
        Assert.Equal(ErrorCode.ClosedChannel, entry.Reason);
        Assert.Null(entry.Failure);
        Assert.Equal(1L, entry.Sequence);

        route.RecordDegradation();
        Assert.Empty(Read(reader));
    }

    [Fact]
    public void should_set_end_reason_even_when_warning_minimum_excludes_end_event()
    {
        var (sink, reader) = Create(LogSeverity.Warning);

        sink.BeginEnd(ErrorCode.ClosedChannel, failure: null);
        sink.FinishEnd();

        Assert.Equal(ErrorCode.ClosedChannel, reader.EndReason);
        Assert.Null(reader.Failure);
        Assert.Equal(0, reader.UnreadCount);
        Assert.Empty(Read(reader));
    }

    [Theory]
    [InlineData(FailureCategory.Write)]
    [InlineData(FailureCategory.Read)]
    [InlineData(FailureCategory.Flush)]
    public void should_record_warning_end_event_for_failure_even_at_warning_minimum(
        FailureCategory category
    )
    {
        var (sink, reader) = Create(LogSeverity.Warning);

        sink.BeginEnd(ErrorCode.ConnectionLoss, category);
        sink.FinishEnd();

        Assert.Equal(ErrorCode.ConnectionLoss, reader.EndReason);
        Assert.Equal(category, reader.Failure);
        var entry = Assert.Single(Read(reader));
        Assert.Equal(LogEventKind.TransportEnd, entry.Kind);
        Assert.Equal(LogSeverity.Warning, entry.Severity);
        Assert.Equal(ErrorCode.ConnectionLoss, entry.Reason);
        Assert.Equal(category, entry.Failure);
    }

    [Fact]
    public void should_overwrite_last_warning_with_transport_end_at_capacity_one()
    {
        var (sink, reader) = Create(LogSeverity.Warning, capacity: 1);
        var route = sink.CreateRoute(1u, Role.Provider);
        route.RecordDegradation();

        sink.BeginEnd(ErrorCode.ConnectionLoss, FailureCategory.Read);
        sink.FinishEnd();

        Assert.Equal(1, reader.UnreadCount);
        Assert.Equal(1, reader.LostEvents);
        var entry = Assert.Single(Read(reader));
        Assert.Equal(LogEventKind.TransportEnd, entry.Kind);
        Assert.Equal(2L, entry.Sequence);
    }

    [Fact]
    public void should_ignore_finish_end_calls_after_first_finish()
    {
        var (sink, reader) = Create(LogSeverity.Information);

        sink.BeginEnd(ErrorCode.ClosedChannel, failure: null);
        sink.FinishEnd();
        sink.FinishEnd();

        Assert.Equal(1, reader.UnreadCount);
        Assert.Single(Read(reader));
    }
}
