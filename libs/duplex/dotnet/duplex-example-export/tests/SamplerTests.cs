using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Example.Export.Tests.Support;
using Typeport.Duplex.Example.Export.Tests.Support.Batches;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests;

public sealed class SamplerTests
{
    [Fact]
    public void should_reject_another_hub_even_on_the_same_thread()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var foreign = new MonitoredHub();
        var transport = foreign.CreateTransport();
        var channel = foreign.Connect(transport);
        Assert.True(channel.TryGetMetrics(out var metrics));

        Assert.Null(fixture.sampler.TryRegister(transport));
        Assert.Null(fixture.sampler.TryRegister(metrics));
        Assert.True(transport.TryTakeLogReader(out var log));
        Assert.Equal(1, log.UnreadCount);
        Assert.True(fixture.sampler.IsDrained);
    }

    [Fact]
    public void should_preserve_local_events_and_the_timer_after_foreign_registrations_and_ticks()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var local = fixture.target.CreateTransport();
        Assert.True(fixture.target.Connect(local).TryGetMetrics(out var channel));
        Assert.NotNull(fixture.sampler.TryRegister(local));
        Assert.NotNull(fixture.sampler.TryRegister(channel));
        fixture.sampler.Start();
        var other = fixture.target.CreateTransport();
        Transport? foreignTransport = null;
        ChannelMetricsReader? foreignMetrics = null;
        Exception? error = null;
        var foreign = new Thread(() =>
        {
            error = Record.Exception(() =>
            {
                var owner = new MonitoredHub();
                foreignTransport = owner.CreateTransport();
                Assert.True(owner.Connect(foreignTransport).TryGetMetrics(out foreignMetrics));
                Assert.Null(fixture.sampler.TryRegister(other));
                Assert.Null(fixture.sampler.TryRegister(channel));
                fixture.sampler.Sample();
                Assert.Throws<InvalidOperationException>(() => fixture.sampler.Stop());
            });
        });
        foreign.Start();
        Assert.True(foreign.Join(TimeSpan.FromSeconds(5)));
        Assert.Null(error);
        Assert.True(other.TryTakeLogReader(out _));
        Assert.NotNull(foreignTransport);
        Assert.NotNull(foreignMetrics);
        Assert.Null(fixture.sampler.TryRegister(foreignTransport));
        Assert.Null(fixture.sampler.TryRegister(foreignMetrics));
        Assert.False(fixture.slot.IsSubmitted);

        fixture.target.Advance(1000);
        var first = fixture.sink.TakeNext();
        WaitForCompletion(fixture.slot);
        Assert.Equal(1, first.SkippedTicks);
        Assert.Single(first.Channels);
        Assert.Single(first.Transports);
        Assert.Equal(LogEventKind.SessionActivation, Assert.Single(first.Events).Kind);
        local.Disconnect();
        fixture.target.Advance(1000);
        var second = fixture.sink.TakeNext();
        Assert.Equal(1, second.SkippedTicks);
        Assert.Equal([2L, 3L, 4L], second.Events.Select(entry => entry.Sequence));
        Assert.Equal(LogEventKind.TransportEnd, second.Events[^1].Kind);
        Assert.True(fixture.sampler.IsDrained);
    }

    [Fact]
    public void should_refuse_empty_registrations_without_consuming_capacity()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var transport = fixture.target.CreateTransport(
            new TransportOptions(events: new EventLogCollector())
        );
        Assert.True(transport.TryTakeLogReader(out var log));
        Assert.Null(fixture.sampler.TryRegister(transport));
        Assert.Null(
            fixture.sampler.TryRegister(fixture.target.CreateTransport(new TransportOptions()))
        );
        transport.Disconnect(FailureCategory.Read);
        Assert.Equal(ErrorCode.ConnectionLoss, log.EndReason);
        Assert.Equal(FailureCategory.Read, log.Failure);
        Assert.True(fixture.sampler.IsDrained);
        Assert.Empty(fixture.ReadSample().Transports);
        Assert.Equal(1, fixture.sampler.TryRegister(fixture.target.CreateTransport()));
    }

    [Fact]
    public void should_distinguish_an_unavailable_log_from_zero_lost_events()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var transport = fixture.target.CreateTransport();
        Assert.True(transport.TryTakeLogReader(out var log));
        Assert.NotNull(fixture.sampler.TryRegister(transport));
        transport.Disconnect(FailureCategory.Read);
        Assert.NotNull(fixture.sampler.TryRegister(fixture.target.CreateTransport()));

        var record = fixture.ReadSample();

        Assert.Null(record.Transports[0].LostEvents);
        Assert.Equal(ErrorCode.ConnectionLoss, record.Transports[0].EndReason);
        Assert.Equal(FailureCategory.Read, record.Transports[0].Failure);
        Assert.Equal(1, log.UnreadCount);
        Assert.Equal(0, record.Transports[1].LostEvents);
    }

    [Fact]
    public void should_rotate_through_more_transports_than_a_batch_holds()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var ids = new List<int>();
        for (var index = 0; index < 40; index++)
            ids.Add(fixture.sampler.TryRegister(fixture.target.CreateTransport())!.Value);
        Assert.Null(fixture.sampler.TryRegister(fixture.target.CreateTransport()));

        var first = fixture.ReadSample().Transports.Select(sample => sample.Id).ToList();
        var second = fixture.ReadSample().Transports.Select(sample => sample.Id).ToList();

        Assert.Equal(ids.Take(32), first);
        Assert.Equal(ids.Skip(32).Concat(ids.Take(24)), second);
    }

    [Fact]
    public void should_export_the_final_sample_once()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var transport = fixture.target.CreateTransport();
        var channel = fixture.target.Connect(transport);
        Assert.True(channel.TryGetMetrics(out var metrics));
        fixture.sampler.TryRegister(transport);
        fixture.sampler.TryRegister(metrics);
        transport.Disconnect(FailureCategory.Framing);
        Assert.False(fixture.sampler.IsDrained);

        var record = fixture.ReadSample();

        var sample = Assert.Single(record.Transports);
        Assert.Equal(TransportPhase.End, sample.Metrics!.Value.Current.Phase);
        Assert.Equal(ErrorCode.ConnectionLoss, sample.EndReason);
        Assert.Equal(FailureCategory.Framing, sample.Failure);
        Assert.Equal(ChannelPhase.End, Assert.Single(record.Channels).Metrics.Current.Phase);
        Assert.Equal(LogEventKind.TransportEnd, record.Events[^1].Kind);
        Assert.True(fixture.sampler.IsDrained);
        Assert.Empty(fixture.ReadSample().Transports);
    }

    [Fact]
    public void should_keep_an_ended_transport_until_its_events_are_read()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        const int sessionCount = 10;
        var transport = fixture.target.CreateTransport();
        fixture.sampler.TryRegister(transport);
        // Each channel logs an activation, an end and a close.
        for (var session = 0; session < sessionCount; session++)
        {
            fixture.target.Connect(transport).Close();
            fixture.target.Hub.RunReadyWork();
        }
        transport.Disconnect();

        Assert.Equal(16, fixture.ReadSample().Events.Length);
        Assert.False(fixture.sampler.IsDrained);
        Assert.Equal(3 * sessionCount + 1 - 16, fixture.ReadSample().Events.Length);
        Assert.True(fixture.sampler.IsDrained);
    }

    [Fact]
    public void should_export_only_what_the_options_enable()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        fixture.sampler.TryRegister(
            fixture.target.CreateTransport(new TransportOptions(TransportMetricsCollector.Instance))
        );
        var transport = fixture.target.CreateTransport(
            new TransportOptions(events: new EventLogCollector())
        );
        fixture.sampler.TryRegister(transport);
        transport.Disconnect(FailureCategory.Flush);

        var record = fixture.ReadSample();

        Assert.NotNull(record.Transports[0].Metrics);
        Assert.Null(record.Transports[1].Metrics);
        Assert.Equal(FailureCategory.Flush, record.Transports[1].Failure);
        Assert.Equal(LogEventKind.TransportEnd, Assert.Single(record.Events).Kind);
        Assert.Single(fixture.ReadSample().Transports);
    }

    [Fact]
    public void should_forget_a_collected_transport()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        fixture.RegisterTemporaryTransport();
        for (var pass = 0; pass < 3; pass++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }

        var metrics = Assert.Single(fixture.ReadSample().Transports).Metrics!.Value.Current;

        Assert.Equal(TransportPhase.Detached, metrics.Phase);
        Assert.Null(metrics.EndReason);
        Assert.True(fixture.sampler.IsDrained);
    }

    [Fact]
    public void should_submit_a_last_batch_when_it_stops()
    {
        using var fixture = new SamplerSetup(capacity: 40);
        var transport = fixture.target.CreateTransport();
        fixture.sampler.TryRegister(transport);
        transport.Disconnect();

        var report = fixture.sampler.Stop();

        Assert.Equal(0, report.OmittedTransports);
        Assert.Equal(0, report.UnreadEvents);
        Assert.Single(fixture.sink.TakeNext().Transports);
        Assert.Null(fixture.sampler.TryRegister(fixture.target.CreateTransport()));
        Assert.Throws<InvalidOperationException>(() => fixture.sampler.Stop());
    }
}
