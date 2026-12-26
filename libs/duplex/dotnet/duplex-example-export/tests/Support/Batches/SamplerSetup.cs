using System.Runtime.CompilerServices;
using static Typeport.Duplex.Example.Export.Tests.Support.RecordingSink;

namespace Typeport.Duplex.Example.Export.Tests.Support.Batches;

public abstract class SamplerSetup : WorkerSetup, IDisposable
{
    private protected const int Interval = 1000;

    private protected readonly ExportWorker worker;
    private protected readonly ExportSlot slot;
    private protected readonly ExportSampler sampler;

    private protected SamplerSetup(int? capacity = null, bool isBlocked = false)
    {
        sink.IsBlocked = isBlocked;
        worker = new ExportWorker(sink);
        slot = worker.TryRegister()!;
        sampler = capacity is int limit
            ? new ExportSampler(target.Hub, slot, limit)
            : new ExportSampler(target.Hub, slot);
    }

    public void Dispose()
    {
        if (worker.Status == WorkerStatus.Running)
            worker.Stop();
    }

    // Separate, so that no local variable of the test can retain the transport.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private protected void RegisterTemporaryTransport() =>
        sampler.TryRegister(target.CreateTransport());

    private protected Copy ReadSample()
    {
        sampler.Sample();
        var record = sink.TakeNext();
        WaitForCompletion(slot);
        return record;
    }
}
