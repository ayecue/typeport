using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests.Support.Batches;

public abstract class SinkSetup
{
    private protected readonly MonitoredHub target = new();

    private protected void Run(IExportSink sink, Transport transport, params Action[] steps)
    {
        var worker = new ExportWorker(sink);
        var slot = worker.TryRegister()!;
        var sampler = new ExportSampler(target.Hub, slot);
        sampler.TryRegister(transport);
        sampler.Sample();
        WaitForCompletion(slot);
        foreach (var step in steps)
        {
            step();
            sampler.Sample();
            WaitForCompletion(slot);
        }
        worker.Stop();
        Assert.True(worker.WaitForEnd(TimeSpan.FromSeconds(10)));
        Assert.Equal(0, worker.FailedBatches);
    }
}
