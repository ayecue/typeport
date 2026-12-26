using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Example.Export.Tests.Support;
using Typeport.Duplex.Example.Export.Tests.Support.Batches;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests;

public sealed class SamplerTests() : SamplerSetup(capacity: 40)
{
    [Fact]
    public void should_reject_another_hub_even_on_the_same_thread()
    {
        var foreign = new MonitoredHub();
        var transport = foreign.CreateTransport();
        var channel = foreign.Connect(transport);
        Assert.True(channel.TryGetMetrics(out var metrics));

        Assert.Null(sampler.TryRegister(transport));
        Assert.Null(sampler.TryRegister(metrics));
        Assert.True(transport.TryTakeLogReader(out var log));
        Assert.Equal(1, log.UnreadCount);
        Assert.True(sampler.IsDrained);
    }

    [Fact]
    public void should_preserve_local_events_and_the_timer_after_foreign_registrations_and_ticks()
    {
        var local = target.CreateTransport();
        Assert.True(target.Connect(local).TryGetMetrics(out var channel));
        Assert.NotNull(sampler.TryRegister(local));
        Assert.NotNull(sampler.TryRegister(channel));
        sampler.Start();
        var other = target.CreateTransport();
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
                Assert.Null(sampler.TryRegister(other));
                Assert.Null(sampler.TryRegister(channel));
                sampler.Sample();
                Assert.Throws<InvalidOperationException>(() => sampler.Stop());
            });
        });
        foreign.Start();
        Assert.True(foreign.Join(TimeSpan.FromSeconds(5)));
        Assert.Null(error);
        Assert.True(other.TryTakeLogReader(out _));
        Assert.NotNull(foreignTransport);
        Assert.NotNull(foreignMetrics);
        Assert.Null(sampler.TryRegister(foreignTransport));
        Assert.Null(sampler.TryRegister(foreignMetrics));
        Assert.False(slot.IsSubmitted);

        target.Advance(1000);
        var first = sink.TakeNext();
        WaitForCompletion(slot);
        Assert.Equal(1, first.SkippedTicks);
        Assert.Single(first.Channels);
        Assert.Single(first.Transports);
        Assert.Equal(LogEventKind.SessionActivated, Assert.Single(first.Events).Kind);
        local.Disconnect();
        target.Advance(1000);
        var second = sink.TakeNext();
        Assert.Equal(1, second.SkippedTicks);
        Assert.Equal([2L, 3L, 4L], second.Events.Select(entry => entry.Sequence));
        Assert.Equal(LogEventKind.TransportEnded, second.Events[^1].Kind);
        Assert.True(sampler.IsDrained);
    }

    [Fact]
    public void should_refuse_empty_registrations_without_consuming_capacity()
    {
        var transport = target.CreateTransport(
            new TransportOptions(events: new EventLogCollector())
        );
        Assert.True(transport.TryTakeLogReader(out var log));
        Assert.Null(sampler.TryRegister(transport));
        Assert.Null(sampler.TryRegister(target.CreateTransport(new TransportOptions())));
        transport.Disconnect(FailureCategory.Read);
        Assert.Equal(ErrorCode.ConnectionLoss, log.EndReason);
        Assert.Equal(FailureCategory.Read, log.Failure);
        Assert.True(sampler.IsDrained);
        Assert.Empty(ReadSample().Transports);
        Assert.Equal(1, sampler.TryRegister(target.CreateTransport()));
    }

    [Fact]
    public void should_distinguish_an_unavailable_log_from_zero_lost_events()
    {
        var transport = target.CreateTransport();
        Assert.True(transport.TryTakeLogReader(out var log));
        Assert.NotNull(sampler.TryRegister(transport));
        transport.Disconnect(FailureCategory.Read);
        Assert.NotNull(sampler.TryRegister(target.CreateTransport()));

        var record = ReadSample();

        Assert.Null(record.Transports[0].LostEvents);
        Assert.Equal(ErrorCode.ConnectionLoss, record.Transports[0].EndReason);
        Assert.Equal(FailureCategory.Read, record.Transports[0].Failure);
        Assert.Equal(1, log.UnreadCount);
        Assert.Equal(0, record.Transports[1].LostEvents);
    }

    [Fact]
    public void should_rotate_through_more_transports_than_a_batch_holds()
    {
        var ids = new List<int>();
        for (var index = 0; index < 40; index++)
            ids.Add(sampler.TryRegister(target.CreateTransport())!.Value);
        Assert.Null(sampler.TryRegister(target.CreateTransport()));

        var first = ReadSample().Transports.Select(sample => sample.Id).ToList();
        var second = ReadSample().Transports.Select(sample => sample.Id).ToList();

        Assert.Equal(ids.Take(32), first);
        Assert.Equal(ids.Skip(32).Concat(ids.Take(24)), second);
    }

    [Fact]
    public void should_export_the_final_sample_once()
    {
        var transport = target.CreateTransport();
        var channel = target.Connect(transport);
        Assert.True(channel.TryGetMetrics(out var metrics));
        sampler.TryRegister(transport);
        sampler.TryRegister(metrics);
        transport.Disconnect(FailureCategory.Framing);
        Assert.False(sampler.IsDrained);

        var record = ReadSample();

        var sample = Assert.Single(record.Transports);
        Assert.Equal(TransportPhase.Ended, sample.Metrics!.Value.Current.Phase);
        Assert.Equal(ErrorCode.ConnectionLoss, sample.EndReason);
        Assert.Equal(FailureCategory.Framing, sample.Failure);
        Assert.Equal(ChannelPhase.Ended, Assert.Single(record.Channels).Metrics.Current.Phase);
        Assert.Equal(LogEventKind.TransportEnded, record.Events[^1].Kind);
        Assert.True(sampler.IsDrained);
        Assert.Empty(ReadSample().Transports);
    }

    [Fact]
    public void should_keep_an_ended_transport_until_its_events_are_read()
    {
        const int sessionCount = 10;
        var transport = target.CreateTransport();
        sampler.TryRegister(transport);
        // Each channel logs an activation, an end and a close.
        for (var session = 0; session < sessionCount; session++)
        {
            target.Connect(transport).Close();
            target.Hub.RunReadyWork();
        }
        transport.Disconnect();

        Assert.Equal(16, ReadSample().Events.Length);
        Assert.False(sampler.IsDrained);
        Assert.Equal(3 * sessionCount + 1 - 16, ReadSample().Events.Length);
        Assert.True(sampler.IsDrained);
    }

    [Fact]
    public void should_export_only_what_the_options_enable()
    {
        sampler.TryRegister(
            target.CreateTransport(new TransportOptions(TransportMetricsCollector.Instance))
        );
        var transport = target.CreateTransport(
            new TransportOptions(events: new EventLogCollector())
        );
        sampler.TryRegister(transport);
        transport.Disconnect(FailureCategory.Flush);

        var record = ReadSample();

        Assert.NotNull(record.Transports[0].Metrics);
        Assert.Null(record.Transports[1].Metrics);
        Assert.Equal(FailureCategory.Flush, record.Transports[1].Failure);
        Assert.Equal(LogEventKind.TransportEnded, Assert.Single(record.Events).Kind);
        Assert.Single(ReadSample().Transports);
    }

    [Fact]
    public void should_forget_a_collected_transport()
    {
        RegisterTemporaryTransport();
        for (var pass = 0; pass < 3; pass++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }

        var metrics = Assert.Single(ReadSample().Transports).Metrics!.Value.Current;

        Assert.Equal(TransportPhase.Detached, metrics.Phase);
        Assert.Null(metrics.EndReason);
        Assert.True(sampler.IsDrained);
    }

    [Fact]
    public void should_submit_a_last_batch_when_it_stops()
    {
        var transport = target.CreateTransport();
        sampler.TryRegister(transport);
        transport.Disconnect();

        var report = sampler.Stop();

        Assert.Equal(0, report.OmittedTransports);
        Assert.Equal(0, report.UnreadEvents);
        Assert.Single(sink.TakeNext().Transports);
        Assert.Null(sampler.TryRegister(target.CreateTransport()));
        Assert.Throws<InvalidOperationException>(() => sampler.Stop());
    }
}
