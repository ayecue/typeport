#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics.Metrics;
using System.Runtime.CompilerServices;

namespace Typeport.Duplex.OpenTelemetry;

internal sealed class InstrumentRecorder<TReader, TCounters, TGauges>
    where TReader : class
    where TCounters : struct
    where TGauges : struct
{
    private sealed class Sample
    {
        public Role? Role;
        public TCounters? Counters;
        public TGauges? Gauges;
    }

    private readonly ConditionalWeakTable<TReader, Sample> samples = new();
    private readonly List<(Counter<long> Counter, Func<TCounters, long?> Read)> counters = new();
    private readonly Meter meter;
    private readonly string prefix;

    public InstrumentRecorder(Meter meter, string group)
    {
        this.meter = meter;
        prefix = $"{meter.Name}.{group}.";
    }

    public void AddCounter(string name, Func<TCounters, long?> read, string unit = "1") =>
        counters.Add((meter.CreateCounter<long>(prefix + name, unit), read));

    public void AddGauge(string name, Func<TGauges, long?> read, string unit = "1") =>
        meter.CreateObservableGauge(prefix + name, () => Observe(read), unit);

    public void Record(TReader reader, TCounters current, TGauges? gauges, Role? role = null)
    {
        var sample = samples.GetOrCreateValue(reader);
        TCounters? previous;
        lock (sample)
        {
            previous = sample.Counters;
            if (previous.HasValue && sample.Role != role)
                throw new ArgumentException("A channel cannot change roles.", nameof(role));
            sample.Role = role;
            sample.Counters = current;
            sample.Gauges = gauges;
        }

        foreach (var (counter, read) in counters)
        {
            if (read(current) is not long value)
                continue;
            var delta = value - (previous.HasValue ? read(previous.Value) ?? 0 : 0);
            if (previous.HasValue && delta <= 0)
                continue;
            if (role.HasValue)
                counter.Add(delta, DuplexTelemetry.GetRoleTag(role.Value));
            else
                counter.Add(delta);
        }
    }

    // The SDK can collect on any thread. Only the application reads the live owners.
    private IEnumerable<Measurement<long>> Observe(Func<TGauges, long?> read)
    {
        long? transport = null;
        long? client = null;
        long? provider = null;
        foreach (var pair in samples)
        {
            var sample = pair.Value;
            lock (sample)
            {
                if (sample.Gauges is not TGauges gauges || read(gauges) is not long value)
                    continue;
                switch (sample.Role)
                {
                    case Role.Client:
                        client = (client ?? 0) + value;
                        break;
                    case Role.Provider:
                        provider = (provider ?? 0) + value;
                        break;
                    default:
                        transport = (transport ?? 0) + value;
                        break;
                }
            }
        }
        if (transport.HasValue)
            yield return new Measurement<long>(transport.Value);
        if (client.HasValue)
            yield return new Measurement<long>(
                client.Value,
                DuplexTelemetry.GetRoleTag(Role.Client)
            );
        if (provider.HasValue)
            yield return new Measurement<long>(
                provider.Value,
                DuplexTelemetry.GetRoleTag(Role.Provider)
            );
    }
}
