using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.OpenTelemetry.Tests.Support;

namespace Typeport.Duplex.OpenTelemetry.Tests;

[Collection(DuplexTelemetry.Scope)]
public sealed class MetricsTests
{
    [Fact]
    public void should_reuse_each_reader_across_collector_lookups()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var transport = new TransportSource();
        var channel = new ChannelSource();
        transport.Observer.RecordReceived(12);
        channel.Observer.RecordSessionStart();
        telemetry.Record(transport.Reader);
        telemetry.Record(channel.Reader, Role.Provider);

        Assert.True(transport.TryGetMetrics(out var network));
        Assert.True(channel.TryGetMetrics(out var calls));
        Assert.Same(transport.Reader, network);
        Assert.Same(channel.Reader, calls);
        telemetry.Record(network);
        telemetry.Record(calls, Role.Provider);
        var values = capture.Collect();
        Assert.Equal(12, values["transport.bytes_received"]);
        Assert.Equal(1, values["channel.sessions_started.provider"]);
        Assert.Equal(7, values["transport.ordered_bytes"]);
        Assert.Equal(3, values["channel.outbound_requests.provider"]);
        GC.KeepAlive(transport);
        GC.KeepAlive(channel);
    }

    [Fact]
    public void should_record_the_transport_counters_and_latest_occupancy()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var source = new TransportSource();
        var observer = source.Observer;
        observer.RecordReceived(60);
        observer.RecordSubmitted(32);
        observer.RecordCompleted();
        observer.RecordInvalidBatch();
        observer.RecordMalformedSlice();
        observer.RecordUnroutedSlice();
        observer.RecordCapacityRequest();
        observer.RecordReadPause();
        observer.RecordDriverBytes(300);
        telemetry.Record(source.Reader);
        telemetry.Record(source.Reader);
        observer.RecordReceived(12);
        telemetry.Record(source.Reader);

        var values = capture.Collect();
        Assert.Equal(19, values.Count);
        Assert.Equal(2, values["transport.records_received"]);
        Assert.Equal(72, values["transport.bytes_received"]);
        Assert.Equal(1, values["transport.records_submitted"]);
        Assert.Equal(32, values["transport.bytes_submitted"]);
        Assert.Equal(1, values["transport.records_completed"]);
        Assert.Equal(0, values["transport.submission_failures"]);
        Assert.Equal(1, values["transport.invalid_batches"]);
        Assert.Equal(1, values["transport.malformed_slices"]);
        Assert.Equal(1, values["transport.unrouted_slices"]);
        Assert.Equal(1, values["transport.capacity_requests"]);
        Assert.Equal(1, values["transport.read_pauses"]);
        Assert.Equal(7, values["transport.ordered_bytes"]);
        Assert.Equal(8, values["transport.pending_strategy_bytes"]);
        Assert.Equal(300, values["transport.driver_bytes_last_observed"]);
        Assert.Equal(1, values["transport.submitted_record_pending"]);
        Assert.Equal(1, values["transport.waiting_for_capacity"]);
        Assert.Equal(0, values["transport.read_pause_active"]);
        Assert.Equal(9, values["transport.ready_dispatch_work"]);
        Assert.Equal(10, values["transport.attached_channels"]);
        GC.KeepAlive(source);
    }

    [Fact]
    public void should_omit_unavailable_measurements()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var transport = new TransportSource(tracked: false);
        var channel = new ChannelSource();
        telemetry.Record(transport.Reader);
        telemetry.Record(channel.Reader, Role.Client);

        var values = capture.Collect();
        Assert.DoesNotContain("transport.records_completed", values.Keys);
        Assert.DoesNotContain("transport.submission_failures", values.Keys);
        Assert.DoesNotContain("transport.driver_bytes_last_observed", values.Keys);
        Assert.DoesNotContain("transport.submitted_record_pending", values.Keys);
        Assert.DoesNotContain("channel.waiting_for_credit.client", values.Keys);
        GC.KeepAlive(transport);
        GC.KeepAlive(channel);
    }

    [Fact]
    public void should_drop_the_last_gauge_when_its_reader_no_longer_reports_it()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var channel = new ChannelSource();
        telemetry.Record(channel.Reader, Role.Provider, detailed: true);
        Assert.Equal(5, capture.Collect()["channel.waiting_for_credit.provider"]);

        telemetry.Record(channel.Reader, Role.Provider);
        Assert.DoesNotContain("channel.waiting_for_credit.provider", capture.Collect().Keys);
        GC.KeepAlive(channel);
    }

    [Fact]
    public void should_count_each_transport_once_and_remove_its_occupancy_after_teardown()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var first = new TransportSource();
        var second = new TransportSource();
        first.Observer.RecordReceived(500);
        second.Observer.RecordReceived(10);
        telemetry.Record(first.Reader);
        telemetry.Record(second.Reader);
        telemetry.Record(first.Reader);
        var before = capture.Collect();
        Assert.Equal(510, before["transport.bytes_received"]);
        Assert.Equal(14, before["transport.ordered_bytes"]);

        first.Observer.BeginEnd(ErrorCode.ConnectionLoss, FailureCategory.Write, first.Occupancy);
        first.Observer.FinishEnd();
        telemetry.Record(first.Reader);
        telemetry.Record(first.Reader);
        second.Observer.RecordReceived(3);
        second.Occupancy = new(1, 0, false, false, false, 0, 0);
        telemetry.Record(second.Reader);
        var after = capture.Collect();
        Assert.Equal(513, after["transport.bytes_received"]);
        Assert.Equal(1, after["transport.submission_failures"]);
        Assert.Equal(1, after["transport.ordered_bytes"]);
        GC.KeepAlive(second);
    }

    [Fact]
    public void should_aggregate_channels_by_role_and_preserve_per_reader_deltas()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var first = new ChannelSource();
        var second = new ChannelSource();
        var provider = new ChannelSource();
        first.Observer.RecordSessionStart();
        first.Observer.RecordSessionEnd();
        first.Observer.RecordSessionStart();
        first.Observer.RecordInvalidNotification();
        second.Observer.RecordSessionStart();
        second.Observer.RecordOverload(new object());
        telemetry.Record(first.Reader, Role.Client, detailed: true);
        telemetry.Record(second.Reader, Role.Client, detailed: true);
        telemetry.Record(first.Reader, Role.Client, detailed: true);
        telemetry.Record(provider.Reader, Role.Provider, detailed: true);

        var values = capture.Collect();
        Assert.Equal(18, values.Count);
        Assert.Equal(3, values["channel.sessions_started.client"]);
        Assert.Equal(1, values["channel.sessions_ended.client"]);
        Assert.Equal(1, values["channel.overload_returns.client"]);
        Assert.Equal(1, values["channel.invalid_notifications.client"]);
        Assert.Equal(4, values["channel.preconnection_messages.client"]);
        Assert.Equal(6, values["channel.outbound_requests.client"]);
        Assert.Equal(8, values["channel.inbound_requests.client"]);
        Assert.Equal(10, values["channel.waiting_for_credit.client"]);
        Assert.Equal(0, values["channel.sessions_started.provider"]);
        Assert.Equal(5, values["channel.waiting_for_credit.provider"]);

        Assert.Throws<ArgumentException>(() => telemetry.Record(first.Reader, Role.Provider));
        Assert.Throws<ArgumentOutOfRangeException>(() => telemetry.Record(second.Reader, (Role)42));
        first.Observer.BeginClose(ErrorCode.Overload, true, first.ReadGauges(true));
        first.Observer.FinishClose();
        telemetry.Record(first.Reader, Role.Client);
        var after = capture.Collect();
        Assert.Equal(1, after["channel.overload_closes.client"]);
        Assert.Equal(3, after["channel.outbound_requests.client"]);
        GC.KeepAlive(second);
        GC.KeepAlive(provider);
    }

    [Fact]
    public async Task should_collect_cached_gauges_off_owner_without_accessing_live_state()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var source = new TransportSource();
        telemetry.Record(source.Reader);
        var values = await Task.Factory.StartNew(
            () =>
            {
                Assert.Throws<InvalidOperationException>(() => telemetry.Record(source.Reader));
                return capture.Collect();
            },
            CancellationToken.None,
            TaskCreationOptions.LongRunning,
            TaskScheduler.Default
        );
        Assert.Equal(10, values["transport.attached_channels"]);
        GC.KeepAlive(source);
    }

    [Fact]
    public void should_preserve_totals_without_retaining_a_detached_owner()
    {
        using var capture = new MetricCapture();
        using var telemetry = new DuplexTelemetry();
        var reader = TransportSource.CreateDetachedReader(telemetry);
        GC.Collect();
        GC.WaitForPendingFinalizers();
        Assert.Equal(TransportPhase.Detached, reader.Read().Phase);
        telemetry.Record(reader);
        var values = capture.Collect();
        Assert.Equal(17, values["transport.bytes_received"]);
        Assert.DoesNotContain("transport.ordered_bytes", values.Keys);
    }
}
