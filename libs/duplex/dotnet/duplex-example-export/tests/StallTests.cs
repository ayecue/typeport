using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Example.Export.Tests.Support.Batches;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests;

public class StallTests
{
    [Fact]
    public void should_skip_ticks_without_reading_events_while_the_sink_blocks()
    {
        using var fixture = new SamplerSetup(isBlocked: true);
        const int skippedCount = 60;
        byte[] invalidBatch = [];
        var transport = fixture.target.CreateTransport();
        fixture.sampler.TryRegister(transport);
        fixture.sampler.Start(SamplerSetup.Interval);
        fixture.target.Advance(SamplerSetup.Interval);
        fixture.sink.WaitForStart();

        fixture.target.Connect(transport);
        Assert.True(transport.TryGetMetrics(out var reader));
        var connectionCount = reader.Read().Counters.RecordsReceived;
        for (var tick = 0; tick < skippedCount; tick++)
        {
            fixture.target.GetReceiver(transport).Receive(invalidBatch);
            fixture.target.Advance(SamplerSetup.Interval);
        }
        Assert.Equal(skippedCount, fixture.sampler.SkippedTicks);
        fixture.sink.Release();
        Assert.Empty(fixture.sink.TakeNext().Events);
        WaitForCompletion(fixture.slot);
        Assert.Equal(0, fixture.sink.WaitingCount);

        fixture.target.Advance(SamplerSetup.Interval);

        var record = fixture.sink.TakeNext();
        Assert.Equal(2, record.Sequence);
        Assert.Equal(skippedCount, record.SkippedTicks);
        Assert.Equal(LogEventKind.SessionActivation, Assert.Single(record.Events).Kind);
        var metrics = Assert.Single(record.Transports).Metrics!.Value;
        Assert.Equal(connectionCount + skippedCount, metrics.Current.Counters.RecordsReceived);
        Assert.Equal(skippedCount, metrics.Current.Counters.InvalidBatches);
        Assert.Equal(0, metrics.Previous!.Value.Counters.RecordsReceived);
        Assert.Equal((skippedCount + 1) * SamplerSetup.Interval, metrics.ElapsedMilliseconds);
        fixture.worker.Stop();
    }

    [Fact]
    public void should_not_catch_up_after_a_late_hub()
    {
        using var fixture = new SamplerSetup(isBlocked: true);
        fixture.sink.Release();
        fixture.sampler.Start(SamplerSetup.Interval);

        fixture.target.Advance(10 * SamplerSetup.Interval);

        Assert.Equal(1, fixture.sink.TakeNext().Sequence);
        WaitForCompletion(fixture.slot);
        Assert.Equal(0, fixture.sink.WaitingCount);
        Assert.Equal(0, fixture.sampler.SkippedTicks);
        fixture.worker.Stop();
    }

    [Fact]
    public void should_stop_at_once_while_the_sink_blocks()
    {
        using var fixture = new SamplerSetup(isBlocked: true);
        var transport = fixture.target.CreateTransport();
        var channel = fixture.target.Connect(transport);
        Assert.True(transport.TryGetMetrics(out var metrics));
        Assert.True(channel.TryGetMetrics(out var channelMetrics));
        fixture.sampler.TryRegister(transport);
        fixture.sampler.TryRegister(channelMetrics);
        fixture.sampler.Sample();
        fixture.sink.WaitForStart();
        StopReport? report = null;

        var stop = fixture.target.Hub.StopAsync(() =>
        {
            transport.Disconnect(FailureCategory.Read);
            report = fixture.sampler.Stop();
        });
        fixture.worker.Stop();

        Assert.True(stop.IsCompletedSuccessfully);
        Assert.False(fixture.worker.WaitForEnd(TimeSpan.Zero));
        Assert.Equal(1, report!.OmittedTransports);
        Assert.Equal(1, report.OmittedChannels);
        Assert.Equal(3, report.UnreadEvents);
        Assert.Equal(1, report.SkippedTicks);
        Assert.True(report.HasPendingBatch);
        Assert.Equal(TransportPhase.End, metrics.Read().Phase);
        Assert.Equal(FailureCategory.Read, metrics.Read().Failure);
        fixture.sink.Release();
        Assert.True(fixture.worker.WaitForEnd(TimeSpan.FromSeconds(10)));
    }
}
