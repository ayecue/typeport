#nullable enable
using System;
using System.Diagnostics.Metrics;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.OpenTelemetry;

public sealed partial class DuplexTelemetry
{
    private readonly Meter meter = new(Scope);
    private readonly InstrumentRecorder<
        TransportMetricsReader,
        TransportCounters,
        TransportGauges
    > transports;
    private readonly InstrumentRecorder<
        ChannelMetricsReader,
        ChannelCounters,
        ChannelGauges
    > channels;

    public DuplexTelemetry()
    {
        transports = new(meter, "transport");
        transports.AddCounter("records_received", c => c.RecordsReceived);
        transports.AddCounter("bytes_received", c => c.BytesReceived, "By");
        transports.AddCounter("records_submitted", c => c.RecordsSubmitted);
        transports.AddCounter("bytes_submitted", c => c.BytesSubmitted, "By");
        transports.AddCounter("records_completed", c => c.RecordsCompleted);
        transports.AddCounter("submission_failures", c => c.SubmissionFailures);
        transports.AddCounter("invalid_batches", c => c.InvalidBatches);
        transports.AddCounter("malformed_slices", c => c.MalformedSlices);
        transports.AddCounter("unrouted_slices", c => c.UnroutedSlices);
        transports.AddCounter("capacity_requests", c => c.CapacityRequests);
        transports.AddCounter("read_pauses", c => c.ReadPauses);
        transports.AddGauge("ordered_bytes", g => g.OrderedBytes, "By");
        transports.AddGauge("pending_strategy_bytes", g => g.StrategyBytes, "By");
        transports.AddGauge("driver_bytes_last_observed", g => g.LastDriverBytes, "By");
        transports.AddGauge(
            "submitted_record_pending",
            g => g.IsSubmissionPending is bool pending ? (pending ? 1 : 0) : null
        );
        transports.AddGauge("waiting_for_capacity", g => g.IsWaitingForCapacity ? 1 : 0);
        transports.AddGauge("read_pause_active", g => g.AreReadsPaused ? 1 : 0);
        transports.AddGauge("ready_dispatch_work", g => g.ReadyMessages);
        transports.AddGauge("attached_channels", g => g.AttachedChannels);

        channels = new(meter, "channel");
        channels.AddCounter("sessions_started", c => c.SessionsStarted);
        channels.AddCounter("sessions_ended", c => c.SessionsEnded);
        channels.AddCounter("overload_returns", c => c.OverloadReturns);
        channels.AddCounter("overload_closes", c => c.OverloadCloses);
        channels.AddCounter("invalid_notifications", c => c.InvalidNotifications);
        channels.AddGauge("preconnection_messages", g => g.PreconnectionMessages);
        channels.AddGauge("outbound_requests", g => g.OutboundRequests);
        channels.AddGauge("inbound_requests", g => g.InboundRequests);
        channels.AddGauge("waiting_for_credit", g => g.AwaitingCredit);
    }

    /// <summary>Call on the hub owner until the transport ends. Sample once more after the end to retire its occupancy.</summary>
    public void Record(TransportMetricsReader reader)
    {
        var sample = reader.Read();
        transports.Record(
            reader,
            sample.Counters,
            sample.Phase == TransportPhase.Active ? sample.Gauges : null
        );
    }

    /// <summary>Call on the hub owner until close. Counting streams waiting for credit scans active requests.</summary>
    public void Record(ChannelMetricsReader reader, Role role, bool detailed = false)
    {
        if (role is not (Role.Client or Role.Provider))
            throw new ArgumentOutOfRangeException(nameof(role));
        var sample = detailed ? reader.ReadDetailed() : reader.Read();
        channels.Record(
            reader,
            sample.Counters,
            sample.Phase == ChannelPhase.Active ? sample.Gauges : null,
            role
        );
    }
}
