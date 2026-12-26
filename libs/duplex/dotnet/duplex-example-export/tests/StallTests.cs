using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Example.Export.Tests.Support.Batches;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests;

public class StallTests() : SamplerSetup(isBlocked: true)
{
    [Fact]
    public void should_skip_ticks_without_reading_events_while_the_sink_blocks()
    {
        const int skippedCount = 60;
        byte[] invalidBatch = [];
        var transport = target.CreateTransport();
        sampler.TryRegister(transport);
        sampler.Start(Interval);
        target.Advance(Interval);
        sink.WaitForStart();

        target.Connect(transport);
        Assert.True(transport.TryGetMetrics(out var reader));
        var connectionCount = reader.Read().Counters.RecordsReceived;
        for (var tick = 0; tick < skippedCount; tick++)
        {
            target.GetReceiver(transport).Receive(invalidBatch);
            target.Advance(Interval);
        }
        Assert.Equal(skippedCount, sampler.SkippedTicks);
        sink.Release();
        Assert.Empty(sink.TakeNext().Events);
        WaitForCompletion(slot);
        Assert.Equal(0, sink.WaitingCount);

        target.Advance(Interval);

        var record = sink.TakeNext();
        Assert.Equal(2, record.Sequence);
        Assert.Equal(skippedCount, record.SkippedTicks);
        Assert.Equal(LogEventKind.SessionActivated, Assert.Single(record.Events).Kind);
        var metrics = Assert.Single(record.Transports).Metrics!.Value;
        Assert.Equal(connectionCount + skippedCount, metrics.Current.Counters.RecordsReceived);
        Assert.Equal(skippedCount, metrics.Current.Counters.InvalidBatches);
        Assert.Equal(0, metrics.Previous!.Value.Counters.RecordsReceived);
        Assert.Equal((skippedCount + 1) * Interval, metrics.ElapsedMilliseconds);
        worker.Stop();
    }

    [Fact]
    public void should_not_catch_up_after_a_late_hub()
    {
        sink.Release();
        sampler.Start(Interval);

        target.Advance(10 * Interval);

        Assert.Equal(1, sink.TakeNext().Sequence);
        WaitForCompletion(slot);
        Assert.Equal(0, sink.WaitingCount);
        Assert.Equal(0, sampler.SkippedTicks);
        worker.Stop();
    }

    [Fact]
    public void should_stop_at_once_while_the_sink_blocks()
    {
        var transport = target.CreateTransport();
        var channel = target.Connect(transport);
        Assert.True(transport.TryGetMetrics(out var metrics));
        Assert.True(channel.TryGetMetrics(out var channelMetrics));
        sampler.TryRegister(transport);
        sampler.TryRegister(channelMetrics);
        sampler.Sample();
        sink.WaitForStart();
        StopReport? report = null;

        var stop = target.Hub.StopAsync(() =>
        {
            transport.Disconnect(FailureCategory.Read);
            report = sampler.Stop();
        });
        worker.Stop();

        Assert.True(stop.IsCompletedSuccessfully);
        Assert.False(worker.WaitForEnd(TimeSpan.Zero));
        Assert.Equal(1, report!.OmittedTransports);
        Assert.Equal(1, report.OmittedChannels);
        Assert.Equal(3, report.UnreadEvents);
        Assert.Equal(1, report.SkippedTicks);
        Assert.True(report.HasPendingBatch);
        Assert.Equal(TransportPhase.Ended, metrics.Read().Phase);
        Assert.Equal(FailureCategory.Read, metrics.Read().Failure);
        sink.Release();
        Assert.True(worker.WaitForEnd(TimeSpan.FromSeconds(10)));
    }
}
