using OpenTelemetry;
using OpenTelemetry.Metrics;

namespace Typeport.Duplex.OpenTelemetry.Tests.Support;

internal sealed class MetricCapture : IDisposable
{
    private readonly List<Metric> metrics = [];
    private readonly MeterProvider provider;

    public MetricCapture() =>
        provider = Sdk.CreateMeterProviderBuilder()
            .AddMeter("typeport.duplex")
            .AddInMemoryExporter(metrics)
            .Build();

    public Dictionary<string, long> Collect()
    {
        metrics.Clear();
        Assert.True(provider.ForceFlush());
        var values = new Dictionary<string, long>();
        foreach (var metric in metrics)
        {
            Assert.Equal("typeport.duplex", metric.MeterName);
            Assert.Equal(metric.Name.Contains("bytes") ? "By" : "1", metric.Unit);
            Assert.StartsWith("typeport.duplex.", metric.Name);
            foreach (ref readonly var point in metric.GetMetricPoints())
            {
                var name = metric.Name["typeport.duplex.".Length..];
                foreach (var tag in point.Tags)
                {
                    Assert.Equal("typeport.duplex.role", tag.Key);
                    Assert.True(tag.Value is "client" or "provider");
                    name += "." + tag.Value;
                }
                values.Add(
                    name,
                    metric.MetricType switch
                    {
                        MetricType.LongSum => point.GetSumLong(),
                        MetricType.LongGauge => point.GetGaugeLastValueLong(),
                        _ => throw new InvalidOperationException(metric.MetricType.ToString()),
                    }
                );
            }
        }
        return values;
    }

    public void Dispose() => provider.Dispose();
}
