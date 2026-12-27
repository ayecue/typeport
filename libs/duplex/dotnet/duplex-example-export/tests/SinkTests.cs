using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Example.Export.Tests.Support;
using Typeport.Duplex.Example.Export.Tests.Support.Batches;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests;

public class SinkTests
{
    [Fact]
    public void should_label_missing_logs_and_cumulative_skips_after_a_clock_failure()
    {
        var fail = false;
        var hub = new Hub(() => fail ? throw new ApplicationException("clock") : 1);
        var output = new StringWriter();
        var worker = new ExportWorker(new WriterSink(output));
        var slot = worker.TryRegister()!;
        var sampler = new ExportSampler(hub, slot);
        var transport = new PeerDriver(hub).CreateTransport(MonitoredHub.Options);
        Assert.True(transport.TryTakeLogReader(out _));
        Assert.NotNull(sampler.TryRegister(transport));
        var metricsOnly = new PeerDriver(hub).CreateTransport(
            options: new TransportOptions(TransportMetricsCollector.Instance)
        );
        Assert.NotNull(sampler.TryRegister(metricsOnly));
        fail = true;
        sampler.Sample();
        fail = false;
        sampler.Sample();
        WaitForCompletion(slot);
        sampler.Sample();
        worker.Stop();

        Assert.True(worker.WaitForEnd(TimeSpan.FromSeconds(10)));
        var text = output.ToString();
        Assert.DoesNotContain("log unavailable", text);
        foreach (var id in new[] { 1, 2 })
            Assert.Single(
                text.Split('\n'),
                line => line.StartsWith($"transport {id}: metrics only")
            );
        Assert.Contains("batch 1: total skipped ticks: 1", text);
        Assert.Contains("batch 2: total skipped ticks: 1", text);
        GC.KeepAlive(transport);
        GC.KeepAlive(metricsOnly);
    }

    [Fact]
    public void should_write_rates_and_events()
    {
        var fixture = new SinkSetup();
        var output = new StringWriter();
        var transport = fixture.target.CreateTransport();
        long receivedCount = 0;
        fixture.Run(
            new WriterSink(output),
            transport,
            () =>
            {
                fixture.target.Connect(transport);
                Assert.True(transport.TryGetMetrics(out var metrics));
                receivedCount = metrics.Read().Counters.BytesReceived;
                fixture.target.Advance(2000);
            },
            () => transport.Disconnect(FailureCategory.Read)
        );

        var text = output.ToString();
        Assert.Contains($"transport 1: Active, received {receivedCount} bytes", text);
        Assert.Contains($"{receivedCount / 2.0:0} bytes/s received", text);
        Assert.Contains("[Information] #1 SessionActivation", text);
        Assert.Contains("[Warning] #4 TransportEnd, ConnectionLoss (Read)", text);
        Assert.DoesNotContain("lost", text);
    }

    [Fact]
    public void should_drop_lines_while_the_main_thread_is_behind()
    {
        var fixture = new SinkSetup();
        var sink = new MainThreadSink(capacity: 2);
        var transport = fixture.target.CreateTransport();
        var lines = new List<string>();

        // Three batches with one line each.
        fixture.Run(sink, transport, () => { }, () => { });

        sink.Print(lines.Add, 1);
        Assert.Single(lines);
        sink.Print(lines.Add, 10);
        Assert.Equal(2, lines.Count);
        Assert.Equal(1, sink.DroppedLines);
    }
}
