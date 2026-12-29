using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Monitoring;

public class EventLogTests
{
    [Fact]
    public void should_record_each_transition_once_and_in_order()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions());
        provider.Open();
        provider.Receive(FixtureSetup.CreateOpenBatch());

        provider.Transport.Disconnect();

        var entries = provider.ReadLog();
        Assert.Equal(
            [
                LogEventKind.SessionActivation,
                LogEventKind.SessionEnd,
                LogEventKind.ChannelClosure,
                LogEventKind.TransportEnd,
            ],
            entries.Select(entry => entry.Kind)
        );
        Assert.Equal([1, 2, 3, 4], entries.Select(entry => entry.Sequence));
        Assert.Equal(Calculation.Definition.ChannelId, entries[0].Channel);
        Assert.Equal(Role.Provider, entries[0].Role);
        Assert.Equal(1, entries[0].Session);
        Assert.Equal(Calculation.Definition.Version, entries[0].Protocol);
        Assert.Equal(ErrorCode.ConnectionLoss, entries[1].Reason);
        Assert.Null(entries[3].Channel);
    }

    [Fact]
    public void should_record_a_session_that_ends_before_its_callback()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions());
        provider.Channel.OnAck += _ => Assert.Fail("The session has already ended");
        // The first query accepts the response. The next one runs inside its flush.
        provider.Driver.OnRandom = () =>
            provider.Driver.OnCapacity = () =>
                provider.Driver.OnCapacity = () => provider.Channel.Close();

        provider.Channel.Send(FixtureSetup.CreateProgress(new("queued")));
        provider.Receive(FixtureSetup.CreateOpenBatch());

        Assert.Equal(
            [LogEventKind.SessionActivation, LogEventKind.SessionEnd, LogEventKind.ChannelClosure],
            provider.ReadLog().Select(entry => entry.Kind)
        );
    }

    [Fact]
    public void should_replace_the_oldest_events_and_count_them()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions(capacity: 2));
        provider.Open();
        provider.Transport.Disconnect();

        Assert.Equal(2, provider.Log!.UnreadCount);
        Assert.Equal(2, provider.Log.LostEvents);
        Assert.Equal([3, 4], provider.ReadLog().Select(entry => entry.Sequence));
        Assert.Equal(0, provider.Log.UnreadCount);
        Assert.Equal(2, provider.Log.LostEvents);
    }

    [Fact]
    public void should_read_at_most_the_requested_events()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions(capacity: 3));
        provider.Open();
        provider.Transport.Disconnect();
        var target = new LogEvent[2];

        Assert.Equal(2, provider.Log!.Read(target));
        Assert.Equal([2, 3], target.Select(entry => entry.Sequence));
        Assert.Equal(1, provider.Log.Read(target));
        Assert.Equal(4, target[0].Sequence);
        Assert.Equal(0, provider.Log.Read(target));
    }

    [Fact]
    public void should_keep_the_end_readable_if_the_log_excludes_it()
    {
        var provider = new MonitoredProvider(
            MonitoredProvider.CreateLogOptions(LogSeverity.Warning)
        );
        provider.Open();

        provider.Transport.Disconnect();

        Assert.Empty(provider.ReadLog());
        Assert.Equal(0, provider.Log!.LostEvents);
        Assert.Equal(ErrorCode.ConnectionLoss, provider.Log.EndReason);
        Assert.Null(provider.Log.Failure);
    }

    [Fact]
    public void should_warn_about_a_transport_failure_and_an_overload()
    {
        var provider = new MonitoredProvider(
            MonitoredProvider.CreateLogOptions(LogSeverity.Warning)
        );
        provider.Channel.Close(ErrorCode.Overload);

        provider.Transport.Disconnect(FailureCategory.Read);

        var entries = provider.ReadLog();
        Assert.Equal(
            [LogEventKind.ChannelClosure, LogEventKind.TransportEnd],
            entries.Select(entry => entry.Kind)
        );
        Assert.Equal(FailureCategory.Read, entries[1].Failure);
    }

    [Fact]
    public void should_warn_about_a_response_the_provider_cannot_prepare()
    {
        var provider = new MonitoredProvider(
            MonitoredProvider.CreateLogOptions(LogSeverity.Warning)
        );
        provider.Driver.OnRandom = () => throw new InvalidOperationException();

        provider.Receive(FixtureSetup.CreateOpenBatch());

        var entry = Assert.Single(provider.ReadLog());
        Assert.Equal(LogEventKind.HandshakeFailure, entry.Kind);
        Assert.Null(entry.Reason);
        Assert.Null(entry.Session);
        Assert.Equal(HandshakeState.Validating, entry.HandshakeState);
        provider.Open();
    }

    [Fact]
    public void should_not_record_refused_versions_or_malformed_input()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions());
        provider.Receive(
            ProviderSetup.EncodeControl(
                new Control(FrameKind.Open)
                {
                    Id = 3,
                    Core = new VersionNumber(2, 0),
                    Protocol = new VersionNumber(999, 0),
                }
            )
        );
        provider.Receive(InvalidBatches.EncodeTruncatedBatch());

        Assert.Empty(provider.ReadLog());
    }

    [Theory]
    [InlineData(0)]
    [InlineData(LogOptions.MaxCapacity + 1)]
    public void should_refuse_a_capacity_out_of_range(int capacity) =>
        Assert.Throws<ArgumentOutOfRangeException>(() => new LogOptions(capacity: capacity));

    [Theory]
    [InlineData(-1)]
    [InlineData((int)LogSeverity.Warning + 1)]
    public void should_refuse_an_unknown_severity(int minimum) =>
        Assert.Equal(
            "minimum",
            Assert
                .Throws<ArgumentOutOfRangeException>(() => new LogOptions((LogSeverity)minimum))
                .ParamName
        );

    [Fact]
    public void should_omit_the_previous_session_from_a_later_close()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions());
        provider.Open();
        provider.Receive(ProviderSetup.EncodeClose());

        provider.Channel.Close();

        Assert.Equal(
            [
                (LogEventKind.SessionActivation, 1L),
                (LogEventKind.SessionEnd, 1L),
                (LogEventKind.ChannelClosure, null),
            ],
            provider.ReadLog().Select(entry => (entry.Kind, entry.Session))
        );
    }

    [Fact]
    public void should_relate_a_close_to_the_session_it_ends()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions());
        provider.Open();
        provider.Receive(ProviderSetup.EncodeClose());
        provider.Open();

        provider.Channel.Close();

        Assert.Equal(
            [
                (LogEventKind.SessionActivation, 2L),
                (LogEventKind.SessionEnd, 2L),
                (LogEventKind.ChannelClosure, 2L),
            ],
            provider.ReadLog().Skip(2).Select(entry => (entry.Kind, entry.Session))
        );
    }

    [Fact]
    public void should_return_the_reader_once()
    {
        var provider = new MonitoredProvider(MonitoredProvider.CreateLogOptions());

        Assert.NotNull(provider.Log);
        Assert.False(provider.Transport.TryTakeLogReader(out _));
    }
}
